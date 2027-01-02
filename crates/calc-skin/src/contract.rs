//! Version and feature negotiation for the view contract (UI_PLAN U0.01, dc-gu3wk).
//!
//! Two checks guard a connection, and they answer different questions:
//!
//! - **Framing.** Every control message is an [`crate::Envelope`] stamped with
//!   [`crate::SCHEMA_VERSION`]. [`crate::decode`] refuses another stamp with
//!   [`Refusal::SchemaMismatch`] before it reads the body.
//! - **Contract.** The first request on a connection is [`crate::WorkbookRequest::Hello`] with the
//!   client's [`Offer`]. The host answers [`crate::WorkbookReply::Welcome`] with the [`Agreement`]:
//!   the same major, the lesser minor and the feature names both sides listed. A different major is
//!   [`Refusal::ContractMismatch`]. Any other request before a Welcome is
//!   [`Refusal::HelloRequired`]. Neither reaches the workbook.
//!
//! The contract starts at 1.0. What 1.0 holds is frozen in `data/contract-baseline.json`. A variant
//! added later is listed in [`ADDED`] with the minor that introduced it and, when it belongs to an
//! optional family, its feature in [`FEATURES`]. A sender checks each message with
//! [`Agreement::admits`], so a peer never receives a variant it did not negotiate. A field added
//! later carries `#[serde(default)]`, and both sides ignore fields they do not know. A change that
//! gives an existing message another meaning needs a new major.
//!
//! `cargo xtask contract-reference` writes the reference from these definitions and
//! `--check` fails when a variant or field is missing from it.

use crate::Refusal;
use serde::ser::{self, Serialize};

/// The contract's major version. Sides with different majors do not talk.
pub const CONTRACT_MAJOR: u32 = 1;
/// The contract's minor version. Two sides use the lesser of their minors.
pub const CONTRACT_MINOR: u32 = 127;

/// A named, optional family of messages introduced after 1.0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Feature {
    pub name: &'static str,
    /// The minor that introduced it.
    pub minor: u32,
    pub summary: &'static str,
}

/// Every feature this build speaks.
pub const FEATURES: &[Feature] = &[Feature {
    name: crate::SURFACES,
    minor: 1,
    summary: "Host surfaces: prompts, file prompts, alerts, forms, contributions, panes and services a host \
              opens on a view, with typed answers and live input (UI_PLAN U0.02).",
}];

/// A variant added to a contract enum after 1.0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Added {
    /// The enum's name as serde writes it, such as `WorkbookRequest`.
    pub family: &'static str,
    /// The variant's name as serde writes it, or `*` for every variant of an enum that is itself new.
    /// A variant such an enum gains in a later minor gets an entry of its own, which is the one that counts.
    pub variant: &'static str,
    /// The minor that introduced it.
    pub minor: u32,
    /// The feature both sides must list, when the variant belongs to one.
    pub feature: Option<&'static str>,
}

/// Every variant added after 1.0. The 1.0 variants are in `data/contract-baseline.json`.
pub const ADDED: &[Added] = &[
    Added { family: "Operation", variant: "CutCells", minor: 1, feature: None },
    Added { family: "Operation", variant: "ClearCopyMark", minor: 1, feature: None },
    Added { family: "WorkbookQuery", variant: "EditPermissions", minor: 2, feature: None },
    Added { family: "WorkbookReply", variant: "Receipt", minor: 3, feature: None },
    Added { family: "Operation", variant: "TakeMarkedCopy", minor: 4, feature: None },
    Added { family: "ModelChange", variant: "CopySheet", minor: 5, feature: None },
    Added { family: "CellBorder", variant: "Line", minor: 6, feature: None },
    Added { family: "Target", variant: "Sheet", minor: 6, feature: None },
    Added { family: "FillArt", variant: "*", minor: 6, feature: None },
    Added { family: "GradientShape", variant: "*", minor: 6, feature: None },
    Added { family: "PromptValue", variant: "Entry", minor: 7, feature: Some(crate::SURFACES) },
    Added { family: "ModelChange", variant: "SetTabColor", minor: 8, feature: None },
    Added { family: "WorkbookQuery", variant: "ColorPalette", minor: 8, feature: None },
    Added { family: "PaletteColor", variant: "*", minor: 8, feature: None },
    Added { family: "Service", variant: "FitContents", minor: 9, feature: Some(crate::SURFACES) },
    Added { family: "Service", variant: "PrintSheet", minor: 9, feature: Some(crate::SURFACES) },
    Added { family: "Service", variant: "PrintSheets", minor: 113, feature: Some(crate::SURFACES) },
    Added { family: "ServiceOutcome", variant: "Fitted", minor: 9, feature: Some(crate::SURFACES) },
    Added { family: "PromptValue", variant: "Empty", minor: 10, feature: Some(crate::SURFACES) },
    Added { family: "SurfaceFault", variant: "Entry", minor: 10, feature: Some(crate::SURFACES) },
    Added { family: "EntryFault", variant: "*", minor: 10, feature: Some(crate::SURFACES) },
    Added { family: "Message", variant: "FileWritten", minor: 10, feature: Some(crate::SURFACES) },
    Added { family: "WorkbookRequest", variant: "GrantFile", minor: 10, feature: Some(crate::SURFACES) },
    Added { family: "WorkbookReply", variant: "Granted", minor: 10, feature: Some(crate::SURFACES) },
    Added { family: "WorkbookRequest", variant: "BlankWorkbook", minor: 11, feature: None },
    Added { family: "ModelChange", variant: "StepIndent", minor: 12, feature: None },
    Added { family: "WorkbookQuery", variant: "CalculationScope", minor: 13, feature: None },
    Added { family: "CalculationNeedKind", variant: "*", minor: 13, feature: None },
    Added { family: "CalculationObstacleKind", variant: "*", minor: 13, feature: None },
    Added { family: "WorkbookQuery", variant: "Properties", minor: 14, feature: None },
    Added { family: "WorkbookPropertyKind", variant: "*", minor: 14, feature: None },
    Added { family: "ConditionalTest", variant: "Ranked", minor: 15, feature: None },
    Added { family: "ConditionalTest", variant: "Average", minor: 15, feature: None },
    Added { family: "ConditionalTest", variant: "Repeated", minor: 15, feature: None },
    Added { family: "ConditionalTest", variant: "ColorScale", minor: 15, feature: None },
    Added { family: "ConditionalTest", variant: "DataBar", minor: 15, feature: None },
    Added { family: "ConditionalTest", variant: "IconSet", minor: 15, feature: None },
    Added { family: "ScaleValue", variant: "*", minor: 15, feature: None },
    Added { family: "ModelChange", variant: "Clear", minor: 16, feature: None },
    Added { family: "ConditionalTest", variant: "Contains", minor: 16, feature: None },
    Added { family: "ConditionalTest", variant: "Dates", minor: 16, feature: None },
    Added { family: "DatePeriod", variant: "*", minor: 16, feature: None },
    Added { family: "ClearWhat", variant: "*", minor: 16, feature: None },
    Added { family: "CellFilter", variant: "Icon", minor: 17, feature: None },
    Added { family: "ModelChange", variant: "SortOnTop", minor: 17, feature: None },
    Added { family: "WorkbookRequest", variant: "ReadCustomization", minor: 18, feature: None },
    Added { family: "WorkbookRequest", variant: "WriteCustomization", minor: 18, feature: None },
    Added { family: "WorkbookReply", variant: "Customization", minor: 18, feature: None },
    Added { family: "WorkbookReply", variant: "CustomizationFile", minor: 18, feature: None },
    Added { family: "CustomizationFormat", variant: "*", minor: 18, feature: None },
    Added { family: "UiName", variant: "*", minor: 18, feature: None },
    Added { family: "UiAnchor", variant: "*", minor: 18, feature: None },
    Added { family: "UiEdit", variant: "*", minor: 18, feature: None },
    Added { family: "ModelChange", variant: "ClearFilter", minor: 19, feature: None },
    Added { family: "FormatColor", variant: "Theme", minor: 19, feature: None },
    Added { family: "WorkbookRequest", variant: "HoldSecret", minor: 20, feature: None },
    Added { family: "WorkbookReply", variant: "SecretHeld", minor: 20, feature: None },
    Added { family: "Operation", variant: "Protect", minor: 20, feature: None },
    Added { family: "Operation", variant: "Unprotect", minor: 20, feature: None },
    Added { family: "Target", variant: "LimitedKey", minor: 20, feature: None },
    Added { family: "LimitedKey", variant: "*", minor: 20, feature: None },
    Added { family: "ProtectionTarget", variant: "*", minor: 20, feature: None },
    Added { family: "Refusal", variant: "PasswordNeeded", minor: 20, feature: None },
    Added { family: "Refusal", variant: "WrongPassword", minor: 20, feature: None },
    Added { family: "ModelChange", variant: "DefaultColumnWidth", minor: 21, feature: None },
    Added { family: "BarFill", variant: "*", minor: 22, feature: None },
    Added { family: "WorkbookQuery", variant: "AgentChat", minor: 23, feature: None },
    Added { family: "Operation", variant: "Say", minor: 23, feature: None },
    Added { family: "Operation", variant: "AdmitAgent", minor: 23, feature: None },
    Added { family: "AgentDoor", variant: "*", minor: 23, feature: None },
    Added { family: "AgentAccess", variant: "*", minor: 125, feature: None },
    Added { family: "Operation", variant: "SetAgentRules", minor: 125, feature: None },
    Added { family: "WorkbookQuery", variant: "AgentPage", minor: 126, feature: None },
    Added { family: "AgentPartBody", variant: "*", minor: 126, feature: None },
    Added { family: "Operation", variant: "CloseAgentPage", minor: 126, feature: None },
    Added { family: "AgentPartBody", variant: "Compare", minor: 127, feature: None },
    Added { family: "AgentPartBody", variant: "Board", minor: 127, feature: None },
    Added { family: "AgentPartBody", variant: "Record", minor: 127, feature: None },
    Added { family: "ModelChange", variant: "PasteText", minor: 24, feature: None },
    Added { family: "Operation", variant: "ToggleHeadings", minor: 25, feature: None },
    Added { family: "ScaleValue", variant: "Automatic", minor: 26, feature: None },
    Added { family: "WorkbookQuery", variant: "TableStyles", minor: 27, feature: None },
    Added { family: "WorkbookQuery", variant: "CellStyles", minor: 27, feature: None },
    Added { family: "ModelChange", variant: "StyleTable", minor: 27, feature: None },
    Added { family: "ModelChange", variant: "ApplyCellStyle", minor: 27, feature: None },
    Added { family: "SparklineKind", variant: "*", minor: 28, feature: None },
    Added { family: "EmptyPoints", variant: "*", minor: 28, feature: None },
    Added { family: "ModelChange", variant: "ShiftTable", minor: 30, feature: None },
    Added { family: "TableShift", variant: "*", minor: 30, feature: None },
    Added { family: "Operation", variant: "SetCalculation", minor: 30, feature: None },
    Added { family: "CalculationMode", variant: "*", minor: 30, feature: None },
    Added { family: "ModelPropertyDiff", variant: "NumberFormat", minor: 31, feature: None },
    Added { family: "ModelChange", variant: "InsertChart", minor: 32, feature: None },
    Added { family: "ModelChange", variant: "InsertSparklines", minor: 32, feature: None },
    Added { family: "WorkbookQuery", variant: "ReviewedCells", minor: 32, feature: None },
    Added { family: "ModelChange", variant: "GoalSeek", minor: 32, feature: None },
    Added { family: "ModelChange", variant: "RemoveDuplicates", minor: 34, feature: None },
    Added { family: "ReviewChange", variant: "ShowNote", minor: 34, feature: None },
    Added { family: "ModelChange", variant: "SplitText", minor: 34, feature: None },
    Added { family: "TextSplit", variant: "*", minor: 34, feature: None },
    Added { family: "SplitColumn", variant: "*", minor: 34, feature: None },
    Added { family: "DateOrder", variant: "*", minor: 34, feature: None },
    Added { family: "WorkbookQuery", variant: "DuplicateRows", minor: 34, feature: None },
    Added { family: "ModelChange", variant: "AdvancedFilter", minor: 35, feature: None },
    Added { family: "ModelChange", variant: "ClearOutline", minor: 35, feature: None },
    Added { family: "WorkbookQuery", variant: "InvalidCells", minor: 35, feature: None },
    Added { family: "WorkbookQuery", variant: "Statistics", minor: 35, feature: None },
    Added { family: "ModelChange", variant: "Subtotal", minor: 41, feature: None },
    Added { family: "ModelChange", variant: "AddCellStyle", minor: 41, feature: None },
    Added { family: "ModelChange", variant: "Consolidate", minor: 41, feature: None },
    Added { family: "ModelChange", variant: "RemoveSubtotals", minor: 41, feature: None },
    Added { family: "ModelChange", variant: "ChangeTable", minor: 41, feature: None },
    Added { family: "TableEdit", variant: "*", minor: 41, feature: None },
    Added { family: "TableOption", variant: "*", minor: 41, feature: None },
    Added { family: "SubtotalFunction", variant: "*", minor: 41, feature: None },
    Added { family: "ModelProperty", variant: "Sparklines", minor: 32, feature: None },
    Added { family: "ChartChoice", variant: "*", minor: 32, feature: None },
    Added { family: "ModelChange", variant: "EditSparklines", minor: 33, feature: None },
    Added { family: "SparklineEdit", variant: "*", minor: 33, feature: None },
    Added { family: "SparklinePoint", variant: "*", minor: 33, feature: None },
    Added { family: "SparklineEnd", variant: "*", minor: 33, feature: None },
    Added { family: "PastePart", variant: "Painted", minor: 36, feature: None },
    Added { family: "ChartChoice", variant: "radar", minor: 41, feature: None },
    Added { family: "ChartChoice", variant: "radar-markers", minor: 41, feature: None },
    Added { family: "ChartChoice", variant: "radar-filled", minor: 41, feature: None },
    Added { family: "ChartChoice", variant: "bubble", minor: 41, feature: None },
    Added { family: "ChartChoice", variant: "stock", minor: 41, feature: None },
    Added { family: "ChartChoice", variant: "treemap", minor: 41, feature: None },
    Added { family: "ChartChoice", variant: "sunburst", minor: 41, feature: None },
    Added { family: "ChartChoice", variant: "histogram", minor: 41, feature: None },
    Added { family: "ChartChoice", variant: "pareto", minor: 41, feature: None },
    Added { family: "ChartChoice", variant: "box-whisker", minor: 41, feature: None },
    Added { family: "ChartChoice", variant: "waterfall", minor: 41, feature: None },
    Added { family: "ChartChoice", variant: "funnel", minor: 41, feature: None },
    Added { family: "ModelChange", variant: "ChangeChart", minor: 41, feature: None },
    Added { family: "ModelChange", variant: "DeleteObjects", minor: 41, feature: None },
    Added { family: "ModelChange", variant: "PlaceObjects", minor: 41, feature: None },
    Added { family: "ChartEdit", variant: "*", minor: 41, feature: None },
    Added { family: "ModelChange", variant: "InsertDrawing", minor: 41, feature: None },
    Added { family: "ModelChange", variant: "ChangeDrawings", minor: 41, feature: None },
    Added { family: "NewDrawing", variant: "*", minor: 41, feature: None },
    Added { family: "DrawingEdit", variant: "*", minor: 41, feature: None },
    Added { family: "ChartSide", variant: "*", minor: 41, feature: None },
    Added { family: "LegendPlace", variant: "*", minor: 41, feature: None },
    Added { family: "LabelPlace", variant: "*", minor: 41, feature: None },
    Added { family: "SparklineEdit", variant: "Data", minor: 37, feature: None },
    Added { family: "SparklineEdit", variant: "Place", minor: 37, feature: None },
    Added { family: "SparklineEdit", variant: "SwitchRowColumn", minor: 37, feature: None },
    Added { family: "SparklineEdit", variant: "Dates", minor: 37, feature: None },
    Added { family: "SparklineEdit", variant: "Several", minor: 37, feature: None },
    Added { family: "WorkbookQuery", variant: "SparklineSources", minor: 37, feature: None },
    Added { family: "WorkbookQuery", variant: "PivotItems", minor: 38, feature: None },
    Added { family: "ModelChange", variant: "FilterPivot", minor: 38, feature: None },
    Added { family: "ModelChange", variant: "SortPivot", minor: 43, feature: None },
    Added { family: "PivotSort", variant: "*", minor: 43, feature: None },
    Added { family: "ModelChange", variant: "FilterPivotBy", minor: 47, feature: None },
    Added { family: "PivotRule", variant: "*", minor: 47, feature: None },
    Added { family: "PivotRule", variant: "Date", minor: 54, feature: None },
    Added { family: "PivotRule", variant: "Period", minor: 54, feature: None },
    Added { family: "PivotTest", variant: "*", minor: 47, feature: None },
    Added { family: "PivotTop", variant: "*", minor: 47, feature: None },
    Added { family: "ModelChange", variant: "FilterColumn", minor: 39, feature: None },
    Added { family: "ColumnFilter", variant: "*", minor: 39, feature: None },
    Added { family: "FilterTest", variant: "*", minor: 39, feature: None },
    Added { family: "FilterPeriod", variant: "*", minor: 39, feature: None },
    Added { family: "FilterContent", variant: "*", minor: 39, feature: None },
    Added { family: "WorkbookQuery", variant: "PivotDetail", minor: 40, feature: None },
    Added { family: "ModelChange", variant: "ShowPivotDetail", minor: 40, feature: None },
    Added { family: "WorkbookQuery", variant: "PivotLabel", minor: 40, feature: None },
    Added { family: "ModelChange", variant: "ExpandPivotItem", minor: 40, feature: None },
    Added { family: "ModelChange", variant: "AddPivotInnerField", minor: 40, feature: None },
    Added { family: "Target", variant: "Typed", minor: 42, feature: None },
    Added { family: "InputSignal", variant: "NamedValue", minor: 44, feature: None },
    Added { family: "WorkbookQuery", variant: "Addins", minor: 45, feature: None },
    Added { family: "Operation", variant: "Addin", minor: 45, feature: None },
    Added { family: "WorkbookRequest", variant: "OfferAddin", minor: 45, feature: None },
    Added { family: "AddinCommand", variant: "*", minor: 45, feature: None },
    Added { family: "AddinWay", variant: "*", minor: 45, feature: None },
    Added { family: "AddinKind", variant: "*", minor: 45, feature: None },
    Added { family: "AddinState", variant: "*", minor: 45, feature: None },
    Added { family: "AddinOrigin", variant: "*", minor: 45, feature: None },
    Added { family: "ModelChange", variant: "FillAcross", minor: 46, feature: None },
    Added { family: "FillAcross", variant: "*", minor: 46, feature: None },
    Added { family: "WorkbookQuery", variant: "Comments", minor: 46, feature: None },
    Added { family: "ModelChange", variant: "ApplyNames", minor: 48, feature: None },
    Added { family: "ModelChange", variant: "DataTable", minor: 48, feature: None },
    Added { family: "ModelProperty", variant: "DataTables", minor: 48, feature: None },
    Added { family: "ModelProperty", variant: "WatchedCells", minor: 48, feature: None },
    Added { family: "ModelChange", variant: "Watch", minor: 48, feature: None },
    Added { family: "WorkbookQuery", variant: "WatchedCells", minor: 48, feature: None },
    Added { family: "SparklineEdit", variant: "Style", minor: 50, feature: None },
    Added { family: "WorkbookQuery", variant: "SparklineStyles", minor: 50, feature: None },
    Added { family: "ChartDestination", variant: "*", minor: 51, feature: None },
    Added { family: "ModelChange", variant: "PasteObjects", minor: 51, feature: None },
    Added { family: "ModelChange", variant: "DuplicateObjects", minor: 51, feature: None },
    Added { family: "ModelChange", variant: "MoveChart", minor: 51, feature: None },
    Added { family: "ModelChange", variant: "InsertChartSheet", minor: 51, feature: None },
    Added { family: "ModelChange", variant: "OutlineSummary", minor: 51, feature: None },
    Added { family: "Operation", variant: "CopyObjects", minor: 51, feature: None },
    Added { family: "DrawingEdit", variant: "OutlineDash", minor: 51, feature: None },
    Added { family: "DrawingEdit", variant: "Arrows", minor: 51, feature: None },
    Added { family: "LineDash", variant: "*", minor: 51, feature: None },
    Added { family: "ChartEdit", variant: "Series", minor: 52, feature: None },
    Added { family: "SeriesKind", variant: "*", minor: 52, feature: None },
    Added { family: "AddinCommand", variant: "Run", minor: 53, feature: None },
    Added { family: "AddinCommand", variant: "WindowsCompatibility", minor: 77, feature: None },
    Added { family: "ModelChange", variant: "Checkboxes", minor: 55, feature: None },
    Added { family: "CheckboxChange", variant: "*", minor: 55, feature: None },
    Added { family: "ModelChange", variant: "ConvertNotes", minor: 55, feature: None },
    Added { family: "ModelChange", variant: "ShowAllNotes", minor: 57, feature: None },
    pane("WorkbookRequest", "PaneContent"),
    pane("WorkbookReply", "PaneContent"),
    pane("SurfaceInput", "Posted"),
    pane("SurfaceMessage", "Posted"),
    Added { family: "ModelChange", variant: "AutoOutline", minor: 58, feature: None },
    Added { family: "DrawingEdit", variant: "AltText", minor: 58, feature: None },
    Added { family: "DrawingEdit", variant: "Blend", minor: 102, feature: None },
    Added { family: "ChartLook", variant: "Blend", minor: 102, feature: None },
    Added { family: "BlendStyle", variant: "*", minor: 102, feature: None },
    Added { family: "ChartEdit", variant: "Lines", minor: 58, feature: None },
    Added { family: "ChartEdit", variant: "UpDownBars", minor: 58, feature: None },
    Added { family: "ChartEdit", variant: "ErrorBars", minor: 58, feature: None },
    Added { family: "ChartEdit", variant: "Trendline", minor: 58, feature: None },
    Added { family: "ChartEdit", variant: "DataTable", minor: 58, feature: None },
    Added { family: "DataTableFacts", variant: "*", minor: 58, feature: None },
    Added { family: "ChartLines", variant: "*", minor: 58, feature: None },
    Added { family: "ErrorBars", variant: "*", minor: 58, feature: None },
    Added { family: "ErrorBarFacts", variant: "*", minor: 58, feature: None },
    Added { family: "TrendlineKind", variant: "*", minor: 58, feature: None },
    Added { family: "Operation", variant: "ChangeEditRange", minor: 59, feature: None },
    Added { family: "Operation", variant: "UnlockRange", minor: 59, feature: None },
    Added { family: "Operation", variant: "RefreshAll", minor: 59, feature: None },
    Added { family: "WorkbookQuery", variant: "Pivot", minor: 60, feature: None },
    Added { family: "ModelChange", variant: "InsertPivot", minor: 60, feature: None },
    Added { family: "ModelChange", variant: "ArrangePivot", minor: 60, feature: None },
    Added { family: "ModelChange", variant: "MovePivot", minor: 60, feature: None },
    Added { family: "ModelChange", variant: "ChangePivot", minor: 60, feature: None },
    Added { family: "PivotEdit", variant: "*", minor: 60, feature: None },
    Added { family: "PivotForm", variant: "*", minor: 60, feature: None },
    Added { family: "PivotSubtotals", variant: "*", minor: 60, feature: None },
    Added { family: "PivotOption", variant: "*", minor: 60, feature: None },
    Added { family: "PivotPlace", variant: "*", minor: 60, feature: None },
    Added { family: "PivotSummary", variant: "*", minor: 60, feature: None },
    Added { family: "Operation", variant: "ControlInput", minor: 61, feature: None },
    Added { family: "ControlInput", variant: "*", minor: 61, feature: None },
    Added { family: "ControlMouse", variant: "*", minor: 61, feature: None },
    Added { family: "Operation", variant: "UseObject", minor: 63, feature: None },
    Added { family: "Operation", variant: "SetWindowsCompatibility", minor: 78, feature: None },
    Added { family: "Operation", variant: "SetWorkbookMacros", minor: 79, feature: None },
    Added { family: "AddinCommand", variant: "MacroSecurity", minor: 79, feature: None },
    Added { family: "Operation", variant: "SwitchWorkbook", minor: 80, feature: None },
    Added { family: "WorkbookQuery", variant: "OpenWorkbooks", minor: 80, feature: None },
    Added { family: "Operation", variant: "CloseWorkbook", minor: 84, feature: None },
    Added { family: "Capability", variant: "WorkbooksBeside", minor: 84, feature: None },
    Added { family: "ObjectUse", variant: "*", minor: 63, feature: None },
    Added { family: "WorkbookQuery", variant: "PivotCell", minor: 64, feature: None },
    Added { family: "WorkbookQuery", variant: "PivotValue", minor: 64, feature: None },
    Added { family: "ModelChange", variant: "SortPivotFrom", minor: 64, feature: None },
    Added { family: "PivotEdit", variant: "value", minor: 64, feature: None },
    Added { family: "PivotEdit", variant: "source", minor: 64, feature: None },
    Added { family: "PivotCalculation", variant: "*", minor: 64, feature: None },
    Added { family: "PivotBase", variant: "*", minor: 64, feature: None },
    Added { family: "WorkbookQuery", variant: "NameValue", minor: 65, feature: None },
    Added { family: "BindingValue", variant: "Name", minor: 66, feature: None },
    Added { family: "Operation", variant: "SetProcessor", minor: 67, feature: None },
    Added { family: "Processor", variant: "*", minor: 67, feature: None },
    Added { family: "PivotEdit", variant: "field", minor: 68, feature: None },
    Added { family: "PivotFieldSubtotals", variant: "*", minor: 68, feature: None },
    Added { family: "ModelChange", variant: "InsertPivotFrom", minor: 69, feature: None },
    Added { family: "ModelChange", variant: "MovePivotToNewSheet", minor: 69, feature: None },
    Added { family: "ModelChange", variant: "DeletePivot", minor: 70, feature: None },
    Added { family: "PivotEdit", variant: "source-text", minor: 69, feature: None },
    Added { family: "PivotEdit", variant: "settings", minor: 71, feature: None },
    Added { family: "WorkbookQuery", variant: "PivotColumns", minor: 72, feature: None },
    Added { family: "ModelChange", variant: "FitPivotColumns", minor: 72, feature: None },
    Added { family: "PivotExpander", variant: "expanded", minor: 73, feature: None },
    Added { family: "PivotExpander", variant: "collapsed", minor: 73, feature: None },
    Added { family: "PivotExpander", variant: "room", minor: 73, feature: None },
    Added { family: "WorkbookQuery", variant: "PivotStyles", minor: 74, feature: None },
    Added { family: "Operation", variant: "SetTableTyping", minor: 75, feature: None },
    Added { family: "DrawingKind", variant: "Slicer", minor: 81, feature: None },
    Added { family: "ModelChange", variant: "InsertSlicers", minor: 81, feature: None },
    Added { family: "Operation", variant: "PressMacroKey", minor: 82, feature: None },
    Added { family: "ModelChange", variant: "ChangePivotItems", minor: 83, feature: None },
    Added { family: "PivotItemEdit", variant: "to", minor: 89, feature: None },
    Added { family: "ModelChange", variant: "CalculatePivotFields", minor: 89, feature: None },
    Added { family: "ModelChange", variant: "ChooseSlicerItems", minor: 90, feature: None },
    Added { family: "ModelChange", variant: "ConnectSlicer", minor: 90, feature: None },
    Added { family: "WorkbookRequest", variant: "TellClick", minor: 91, feature: None },
    Added { family: "WorkbookRequest", variant: "Press", minor: 109, feature: None },
    Added { family: "WorkbookReply", variant: "Clicked", minor: 91, feature: None },
    Added { family: "ViewRequest", variant: "FinishClick", minor: 91, feature: None },
    Added { family: "WorkbookQuery", variant: "PivotItemFormulas", minor: 92, feature: None },
    Added { family: "WorkbookQuery", variant: "PivotPages", minor: 92, feature: None },
    Added { family: "ModelChange", variant: "CalculatePivotItems", minor: 92, feature: None },
    Added { family: "ModelChange", variant: "OrderPivotFormulas", minor: 92, feature: None },
    Added { family: "ModelChange", variant: "ListPivotFormulas", minor: 92, feature: None },
    Added { family: "ModelChange", variant: "ShowPivotPage", minor: 92, feature: None },
    Added { family: "Operation", variant: "PasteCut", minor: 95, feature: None },
    Added { family: "FillHandleChoice", variant: "Days", minor: 94, feature: None },
    Added { family: "FillHandleChoice", variant: "Weekdays", minor: 94, feature: None },
    Added { family: "FillHandleChoice", variant: "Months", minor: 94, feature: None },
    Added { family: "FillHandleChoice", variant: "Years", minor: 94, feature: None },
    Added { family: "Operation", variant: "SetExcelVersion", minor: 93, feature: None },
    Added { family: "PivotItemEdit", variant: "*", minor: 83, feature: None },
    Added { family: "PivotItemMove", variant: "*", minor: 83, feature: None },
    Added { family: "ModelChange", variant: "GroupPivotItems", minor: 85, feature: None },
    Added { family: "PivotGroupEdit", variant: "*", minor: 85, feature: None },
    Added { family: "PivotPeriod", variant: "*", minor: 85, feature: None },
    Added { family: "ReviewChange", variant: "PlaceNote", minor: 84, feature: None },
    Added { family: "WorkbookQuery", variant: "Functions", minor: 88, feature: None },
    Added { family: "FunctionSource", variant: "*", minor: 88, feature: None },
    Added { family: "TextScript", variant: "*", minor: 85, feature: None },
    Added { family: "CellScript", variant: "*", minor: 92, feature: None },
    Added { family: "Operation", variant: "SetMacroCodeAccess", minor: 95, feature: None },
    Added { family: "ViewRequest", variant: "PressKeys", minor: 96, feature: None },
    Added { family: "ViewRequest", variant: "ScrollTo", minor: 107, feature: None },
    Added { family: "ViewRequest", variant: "RunOfficeCommand", minor: 111, feature: None },
    Added { family: "ModelChange", variant: "Iteration", minor: 115, feature: None },
    Added { family: "ModelProperty", variant: "Iteration", minor: 115, feature: None },
    Added { family: "WorkbookQuery", variant: "Responses", minor: 117, feature: None },
    Added { family: "Response", variant: "*", minor: 117, feature: None },
    Added { family: "WorkbookQuery", variant: "Drivers", minor: 118, feature: None },
    Added { family: "WorkbookQuery", variant: "Trials", minor: 118, feature: None },
    Added { family: "WorkbookQuery", variant: "ScenarioCases", minor: 118, feature: None },
    Added { family: "WorkbookQuery", variant: "FastCalc", minor: 120, feature: None },
    Added { family: "TrialAnswer", variant: "*", minor: 118, feature: None },
    Added { family: "ModelChange", variant: "SaveScenarioValues", minor: 118, feature: None },
    Added { family: "ScenarioChange", variant: "Values", minor: 118, feature: None },
    Added { family: "Operation", variant: "CheckStructurePassword", minor: 119, feature: None },
    Added { family: "Operation", variant: "WroteCopy", minor: 121, feature: None },
    Added { family: "Event", variant: "ClipboardWritten", minor: 121, feature: None },
    Added { family: "WorkbookQuery", variant: "GoalSeek", minor: 122, feature: None },
    Added { family: "GoalSeekEnd", variant: "*", minor: 122, feature: None },
    Added { family: "WorkbookQuery", variant: "NowText", minor: 124, feature: None },
    Added { family: "WorkbookRequest", variant: "TellLinkFollowed", minor: 97, feature: None },
    Added { family: "ChartEdit", variant: "Remove", minor: 98, feature: None },
    Added { family: "ChartEdit", variant: "Text", minor: 98, feature: None },
    Added { family: "ChartPart", variant: "*", minor: 98, feature: None },
    Added { family: "ChartEdit", variant: "Data", minor: 99, feature: None },
    Added { family: "ChartEdit", variant: "Style", minor: 99, feature: None },
    Added { family: "ChartEdit", variant: "Layout", minor: 100, feature: None },
    Added { family: "ChartEdit", variant: "MoveLabel", minor: 100, feature: None },
    Added { family: "ChartPart", variant: "Label", minor: 100, feature: None },
    Added { family: "ChartEdit", variant: "SeriesFormat", minor: 100, feature: None },
    Added { family: "ChartEdit", variant: "LabelsFormat", minor: 100, feature: None },
    Added { family: "ChartEdit", variant: "AxisFormat", minor: 100, feature: None },
    Added { family: "AxisMarks", variant: "*", minor: 100, feature: None },
    Added { family: "AxisLabels", variant: "*", minor: 100, feature: None },
    Added { family: "ChartEdit", variant: "Place", minor: 100, feature: None },
    Added { family: "ChartEdit", variant: "Axes", minor: 100, feature: None },
    Added { family: "ChartEdit", variant: "NoGridlines", minor: 100, feature: None },
    Added { family: "ChartEdit", variant: "Colors", minor: 99, feature: None },
    Added { family: "ChartEdit", variant: "Look", minor: 99, feature: None },
    Added { family: "ChartEdit", variant: "MatchStyle", minor: 99, feature: None },
    Added { family: "ChartEdit", variant: "Formula", minor: 103, feature: None },
    Added { family: "ChartEdit", variant: "TrendlineFormat", minor: 104, feature: None },
    Added { family: "ChartEdit", variant: "ErrorBarsFormat", minor: 104, feature: None },
    Added { family: "ChartEdit", variant: "PartFormat", minor: 108, feature: None },
    Added { family: "ErrorBarSides", variant: "*", minor: 104, feature: None },
    Added { family: "ErrorBarAmount", variant: "*", minor: 104, feature: None },
    Added { family: "DrawingEdit", variant: "Font", minor: 105, feature: None },
    Added { family: "ChartLook", variant: "Font", minor: 105, feature: None },
    Added { family: "DrawingEdit", variant: "Shadow", minor: 106, feature: None },
    Added { family: "ChartLook", variant: "Shadow", minor: 106, feature: None },
    Added { family: "ChartLook", variant: "FillAutomatic", minor: 108, feature: None },
    Added { family: "ChartLook", variant: "OutlineAutomatic", minor: 108, feature: None },
    Added { family: "ChartLook", variant: "OutlineWidthAutomatic", minor: 108, feature: None },
    Added { family: "PartColor", variant: "*", minor: 108, feature: None },
    Added { family: "ShadowPlace", variant: "*", minor: 106, feature: None },
    Added { family: "ChartLook", variant: "*", minor: 99, feature: None },
    Added { family: "WorkbookQuery", variant: "ChartStyles", minor: 99, feature: None },
    Added { family: "WorkbookQuery", variant: "ChartLayouts", minor: 100, feature: None },
    Added { family: "WorkbookQuery", variant: "ChartColors", minor: 99, feature: None },
    Added { family: "FileKind", variant: "Folder", minor: 85, feature: Some(crate::SURFACES) },
    surface("Message", "Surface"),
    surface("WorkbookRequest", "AnswerSurface"),
    surface("WorkbookRequest", "SurfaceInput"),
    surface("Refusal", "SurfaceRefused"),
    surface("Event", "Debug"),
    surface("SurfaceMessage", "*"),
    surface("SurfaceOwner", "*"),
    surface("SurfaceBody", "*"),
    surface("Prompt", "*"),
    surface("MsgBoxButtons", "*"),
    surface("MsgBoxIcon", "*"),
    surface("PromptValue", "*"),
    surface("FileKind", "*"),
    surface("SurfaceValue", "*"),
    surface("ContributionPlacement", "*"),
    surface("PaneSide", "*"),
    surface("Service", "*"),
    surface("SurfacePatch", "*"),
    surface("SurfaceEnd", "*"),
    surface("PaneOutcome", "*"),
    surface("ServiceOutcome", "*"),
    surface("SurfaceAnswer", "*"),
    surface("Invocation", "*"),
    surface("SurfaceInput", "*"),
    surface("SurfaceFault", "*"),
];

const fn surface(family: &'static str, variant: &'static str) -> Added {
    Added { family, variant, minor: 1, feature: Some(crate::SURFACES) }
}

const fn pane(family: &'static str, variant: &'static str) -> Added {
    Added { family, variant, minor: 56, feature: Some(crate::SURFACES) }
}

/// The entry for `family::variant` in `added`: its own, else the one for its whole enum.
pub fn added_entry<'a>(added: &'a [Added], family: &str, variant: &str) -> Option<&'a Added> {
    added
        .iter()
        .find(|entry| entry.family == family && entry.variant == variant)
        .or_else(|| added.iter().find(|entry| entry.family == family && entry.variant == "*"))
}

/// The frozen 1.0 contract: each enum's variants and each struct's fields, as JSON.
pub const BASELINE: &str = match core::str::from_utf8(include_bytes!("../data/contract-baseline.json")) {
    Ok(text) => text,
    Err(_) => panic!("the baseline is UTF-8"),
};

/// One message of the contract, built from the typed definitions, for the reference.
#[derive(Clone, Debug, PartialEq)]
pub struct Example {
    pub name: &'static str,
    pub note: &'static str,
    /// The minor and the features a connection needs before this message may be sent.
    pub minor: u32,
    pub features: &'static [&'static str],
    pub envelope: crate::Envelope,
}

/// The reference's examples: at least one of each kind of message. `cargo xtask contract-reference`
/// prints them and checks that each crosses the wire unchanged within its version.
pub fn contract_examples() -> Vec<Example> {
    use crate::grid::{Area, Key, Sheet};
    use crate::{
        Budget, Capabilities, Capability, Envelope, Event, Frame, Interest, Message, Operation, Origin, Selection,
        SelectionCause, SourceRef, Stamp, ViewId, WatchId, WorkbookQuery, WorkbookReply, WorkbookRequest, WritePolicy,
    };
    let budget = Budget { cells: 4096, nodes: 4096, edges: 4096, bytes: 4 * 1024 * 1024, millis: 100 };
    let stamp = Stamp { workbook: 1.into(), model: 4.into(), view: 9.into(), calc: 4.into() };
    let sheet = Sheet(1, 0);
    let example = |name, note, envelope| Example { name, note, minor: 0, features: &[], envelope };
    let request = |number, request| Envelope::new(number, Message::WorkbookRequest(request));
    let reply = |number, reply| Envelope::new(number, Message::WorkbookReply(reply));
    vec![
        example("Hello", "The first request on a connection.", Envelope::hello(1)),
        example(
            "Welcome",
            "The host's answer to a Hello: what was settled and what this connection can do.",
            reply(1, WorkbookReply::Welcome {
                major: CONTRACT_MAJOR,
                minor: 0,
                features: Vec::new(),
                capabilities: Capabilities {
                    read_only: false,
                    supported: vec![Capability::Workbook, Capability::Printing],
                    platform_reserved_chords: Vec::new(),
                    origin: Some(Origin::User { view: ViewId("classic".into()) }),
                    write: Some(WritePolicy::Commit),
                },
                incarnation: 1_871_512_345_678_901,
                window: 1,
            }),
        ),
        example(
            "A request before Hello",
            "Refused without reaching the workbook. A page that gets this is older than its host.",
            Envelope::new(1, Message::Failure(Refusal::HelloRequired { major: CONTRACT_MAJOR, minor: 0 })),
        ),
        example(
            "A Hello of another major",
            "Refused: the two sides do not talk.",
            Envelope::new(1, Message::Failure(Refusal::ContractMismatch { expected: CONTRACT_MAJOR, received: 2 })),
        ),
        example(
            "Ask",
            "One answer to one query, within a budget.",
            request(2, WorkbookRequest::Ask { query: WorkbookQuery::Summary, budget }),
        ),
        example(
            "Watch",
            "A standing query. Its answers arrive in frames under the watch the reply names.",
            request(3, WorkbookRequest::Watch {
                query: WorkbookQuery::Cells {
                    interest: Interest::Area(Area(Key(sheet.0, sheet.1, 1, 1), Key(sheet.0, sheet.1, 40, 12))),
                },
                budget,
            }),
        ),
        example("Watching", "The reply to a Watch.", reply(3, WorkbookReply::Watching(WatchId(7)))),
        example("Run", "An operation on the workbook. The reply is the stamp it produced.", request(4, WorkbookRequest::Run(Operation::Undo))),
        example("Stamp", "The reply to a commit or an operation.", reply(4, WorkbookReply::Stamp(stamp))),
        example(
            "Frame",
            "What the host publishes without being asked: the workbook's stamp, events and watch updates. Its request number is 0.",
            Envelope::new(0, Message::Frame(Frame {
                stamp,
                events: vec![Event::Selection {
                    selection: Selection {
                        seq: 3,
                        target: SourceRef::Workbook,
                        active: Some(Key(sheet.0, sheet.1, 2, 2)),
                        grouped: Vec::new(),
                        item: None,
                    },
                    cause: SelectionCause::Open,
                }],
                updates: Vec::new(),
            })),
        ),
        example(
            "A refused write",
            "A typed refusal in place of a reply.",
            Envelope::new(5, Message::Failure(Refusal::ReadOnly)),
        ),
    ]
}

/// What one side speaks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub major: u32,
    pub minor: u32,
    pub features: Vec<String>,
}

impl Offer {
    /// This build's version and features.
    pub fn current() -> Self {
        Self {
            major: CONTRACT_MAJOR,
            minor: CONTRACT_MINOR,
            features: FEATURES.iter().map(|feature| feature.name.to_owned()).collect(),
        }
    }

    /// Settle with a peer that speaks `major.minor` and `features`: the lesser minor and the
    /// features both list that the agreed minor has, in this side's order. A different major is refused.
    pub fn agree(&self, major: u32, minor: u32, features: &[String]) -> Result<Agreement, Refusal> {
        if major != self.major {
            return Err(Refusal::ContractMismatch { expected: self.major, received: major });
        }
        let minor = self.minor.min(minor);
        // A feature belongs to the minor that introduced it: below that minor it is not agreed, whoever lists it.
        let known = |name: &String| FEATURES.iter().all(|feature| feature.name != name.as_str() || feature.minor <= minor);
        Ok(Agreement {
            major,
            minor,
            features: self.features.iter().filter(|name| features.contains(name) && known(name)).cloned().collect(),
        })
    }
}

impl Default for Offer {
    fn default() -> Self {
        Self::current()
    }
}

/// What two sides settled on for one connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agreement {
    pub major: u32,
    pub minor: u32,
    pub features: Vec<String>,
}

impl Agreement {
    pub fn has(&self, feature: &str) -> bool {
        self.features.iter().any(|name| name == feature)
    }

    /// Whether everything this build can send is negotiated, so no message needs checking.
    fn complete(&self, added: &[Added]) -> bool {
        added.iter().all(|entry| self.admits_entry(entry))
    }

    fn admits_entry(&self, entry: &Added) -> bool {
        entry.minor <= self.minor && entry.feature.is_none_or(|feature| self.has(feature))
    }

    /// Check that every enum variant in `message` is negotiated. A sender calls this before a
    /// message leaves and a receiver before it acts on one.
    pub fn admits<T: Serialize + ?Sized>(&self, message: &T) -> Result<(), Refusal> {
        self.admits_with(ADDED, message)
    }

    /// [`Agreement::admits`] against `added` in place of this build's [`ADDED`].
    pub fn admits_with<T: Serialize + ?Sized>(&self, added: &[Added], message: &T) -> Result<(), Refusal> {
        if self.complete(added) {
            return Ok(());
        }
        let mut refused = None;
        variants(message, &mut |family, variant| {
            if refused.is_some() {
                return;
            }
            if let Some(entry) = added_entry(added, family, variant).filter(|entry| !self.admits_entry(entry)) {
                refused = Some(Refusal::NotNegotiated {
                    what: format!("{family}::{variant}"),
                    minor: entry.minor,
                    feature: entry.feature.map(str::to_owned),
                });
            }
        });
        refused.map_or(Ok(()), Err)
    }
}

/// Call `visit(enum, variant)` for every enum variant `value` serializes, outermost first.
/// The names are the ones serde writes. Opaque JSON (`serde_json::Value`) holds none.
pub fn variants<T: Serialize + ?Sized>(value: &T, visit: &mut dyn FnMut(&'static str, &'static str)) {
    let _ = value.serialize(Walk { visit });
}

/// The variant of `value` itself, when it is an enum.
pub fn variant_name<T: Serialize + ?Sized>(value: &T) -> Option<&'static str> {
    let mut first = None;
    variants(value, &mut |_, variant| {
        first.get_or_insert(variant);
    });
    first
}

struct Walk<'a> {
    visit: &'a mut dyn FnMut(&'static str, &'static str),
}

#[derive(Debug)]
struct Never;

impl std::fmt::Display for Never {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a value could not be walked")
    }
}

impl std::error::Error for Never {}

impl ser::Error for Never {
    fn custom<T: std::fmt::Display>(_: T) -> Self {
        Never
    }
}

macro_rules! leaf {
    ($($name:ident($type:ty)),*) => {
        $(fn $name(self, _: $type) -> Result<(), Never> { Ok(()) })*
    };
}

impl<'a> ser::Serializer for Walk<'a> {
    type Ok = ();
    type Error = Never;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Self;
    type SerializeMap = Self;
    type SerializeStruct = Self;
    type SerializeStructVariant = Self;

    leaf!(
        serialize_bool(bool), serialize_i8(i8), serialize_i16(i16), serialize_i32(i32), serialize_i64(i64),
        serialize_i128(i128), serialize_u8(u8), serialize_u16(u16), serialize_u32(u32), serialize_u64(u64),
        serialize_u128(u128), serialize_f32(f32), serialize_f64(f64), serialize_char(char), serialize_str(&str),
        serialize_bytes(&[u8]), serialize_unit_struct(&'static str)
    );

    fn serialize_none(self) -> Result<(), Never> {
        Ok(())
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), Never> {
        value.serialize(self)
    }
    fn serialize_unit(self) -> Result<(), Never> {
        Ok(())
    }
    fn serialize_unit_variant(self, name: &'static str, _: u32, variant: &'static str) -> Result<(), Never> {
        (self.visit)(name, variant);
        Ok(())
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, _: &'static str, value: &T) -> Result<(), Never> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        _: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<(), Never> {
        (self.visit)(name, variant);
        value.serialize(self)
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Self, Never> {
        Ok(self)
    }
    fn serialize_tuple(self, _: usize) -> Result<Self, Never> {
        Ok(self)
    }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Self, Never> {
        Ok(self)
    }
    fn serialize_tuple_variant(self, name: &'static str, _: u32, variant: &'static str, _: usize) -> Result<Self, Never> {
        (self.visit)(name, variant);
        Ok(self)
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Self, Never> {
        Ok(self)
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self, Never> {
        Ok(self)
    }
    fn serialize_struct_variant(self, name: &'static str, _: u32, variant: &'static str, _: usize) -> Result<Self, Never> {
        (self.visit)(name, variant);
        Ok(self)
    }
}

macro_rules! compound {
    ($($trait:ident { $($method:ident($($key:ty)?)),* }),*) => {
        $(impl<'a> ser::$trait for Walk<'a> {
            type Ok = ();
            type Error = Never;
            $(fn $method<T: Serialize + ?Sized>(&mut self, $(_: $key,)? value: &T) -> Result<(), Never> {
                value.serialize(Walk { visit: &mut *self.visit })
            })*
            fn end(self) -> Result<(), Never> {
                Ok(())
            }
        })*
    };
}

compound!(
    SerializeSeq { serialize_element() },
    SerializeTuple { serialize_element() },
    SerializeTupleStruct { serialize_field() },
    SerializeTupleVariant { serialize_field() },
    SerializeMap { serialize_key(), serialize_value() },
    SerializeStruct { serialize_field(&'static str) },
    SerializeStructVariant { serialize_field(&'static str) }
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Capabilities, Capability, Envelope, Message, WorkbookReply, WorkbookRequest};

    fn offer(minor: u32, features: &[&str]) -> Offer {
        Offer { major: 1, minor, features: features.iter().map(|name| (*name).to_owned()).collect() }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn two_sides_settle_on_the_lesser_minor_and_the_features_both_list() {
        let host = offer(3, &["surfaces", "arrangements", "ink"]);
        let older = host.agree(1, 1, &["ink".into(), "surfaces".into(), "unknown".into()]).unwrap();
        assert_eq!(older, Agreement { major: 1, minor: 1, features: vec!["surfaces".into(), "ink".into()] });
        let newer = host.agree(1, 9, &[]).unwrap();
        assert_eq!((newer.minor, newer.features.len()), (3, 0));
        assert_eq!(
            host.agree(2, 0, &["surfaces".into()]),
            Err(Refusal::ContractMismatch { expected: 1, received: 2 })
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn this_build_lists_each_feature_once_and_no_addition_is_ahead_of_its_minor() {
        let mut names: Vec<_> = FEATURES.iter().map(|feature| feature.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), FEATURES.len());
        assert!(FEATURES.iter().all(|feature| (1..=CONTRACT_MINOR).contains(&feature.minor)));
        for entry in ADDED {
            assert!((1..=CONTRACT_MINOR).contains(&entry.minor), "{entry:?}");
            let feature = entry.feature.map(|name| FEATURES.iter().find(|feature| feature.name == name).unwrap());
            assert!(feature.is_none_or(|feature| feature.minor <= entry.minor), "{entry:?}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn every_variant_in_a_message_is_visited_under_its_enum() {
        let message = Envelope::new(
            1,
            Message::WorkbookReply(WorkbookReply::Welcome {
                major: 1,
                minor: 0,
                features: Vec::new(),
                capabilities: Capabilities {
                    supported: vec![Capability::Workbook, Capability::Printing],
                    ..Capabilities::default()
                },
                incarnation: 7,
                window: 1,
            }),
        );
        let mut seen = Vec::new();
        variants(&message, &mut |family, variant| seen.push((family, variant)));
        assert_eq!(
            seen,
            [
                ("Message", "WorkbookReply"),
                ("WorkbookReply", "Welcome"),
                ("Capability", "Workbook"),
                ("Capability", "Printing"),
            ]
        );
        assert_eq!(variant_name(&WorkbookRequest::ResetTiles), Some("ResetTiles"));
        assert_eq!(variant_name(&3_u32), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_message_goes_out_only_when_its_minor_and_feature_are_negotiated() {
        // A later build's table, applied to variants that exist today.
        let added = [
            Added { family: "WorkbookRequest", variant: "ResetTiles", minor: 1, feature: None },
            Added { family: "Capability", variant: "Printing", minor: 1, feature: Some("print") },
        ];
        let later = offer(1, &["print"]);
        let request = Message::WorkbookRequest(WorkbookRequest::ResetTiles);
        let printing = Capabilities { supported: vec![Capability::Workbook, Capability::Printing], ..Capabilities::default() };

        let same = later.agree(1, 1, &["print".into()]).unwrap();
        assert_eq!(same.admits_with(&added, &request), Ok(()));
        assert_eq!(same.admits_with(&added, &printing), Ok(()));

        let older = later.agree(1, 0, &[]).unwrap();
        assert_eq!(
            older.admits_with(&added, &request),
            Err(Refusal::NotNegotiated { what: "WorkbookRequest::ResetTiles".into(), minor: 1, feature: None })
        );
        assert_eq!(older.admits_with(&added, &Message::WorkbookRequest(WorkbookRequest::AskScroll { sheet: crate::grid::Sheet(1, 0) })), Ok(()));

        let without_print = later.agree(1, 1, &[]).unwrap();
        assert_eq!(without_print.admits_with(&added, &request), Ok(()));
        assert_eq!(
            without_print.admits_with(&added, &printing),
            Err(Refusal::NotNegotiated { what: "Capability::Printing".into(), minor: 1, feature: Some("print".into()) })
        );
    }
}
