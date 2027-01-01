//! Workbook commands shared by every host client. Excel rules are prepared here before
//! the session commits one transaction, records history and recalculates.
use crate::filter::MarkKind;
use calc_doc_model::SortedKey;
use crate::value::{CalcValue, CellKey, GridArea, SheetId};
use crate::{Axis, CellEdit, HostState, SheetEdit, SheetKey, SheetName, SheetVisibility};
use std::collections::{BTreeMap, BTreeSet};

/// Input to a chart series source edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChartSeriesSource {
    /// A worksheet reference.
    Reference(String),
    /// A sequence of literal points.
    Literal(calc_doc_model::ChartData),
}

impl From<String> for ChartSeriesSource {
    fn from(reference: String) -> Self {
        Self::Reference(reference)
    }
}

impl From<&str> for ChartSeriesSource {
    fn from(reference: &str) -> Self {
        Self::Reference(reference.to_owned())
    }
}

/// Sort columns in priority order, with an independent direction per column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SortKey {
    /// One-based worksheet column to compare.
    pub column: u32,
    /// Whether to put larger values first.
    pub descending: bool,
}

/// Optional custom orders or bounded case-sensitive text keys.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SortOptions {
    /// Whether case affects supported text comparisons.
    pub case_sensitive: bool,
    /// The texts of each sort key in their order, first key first. A missing or empty list uses the default ordering.
    pub custom_orders: Vec<Vec<String>>,
    /// The keys that look at a color or an icon instead of values: the rows that show it come first, or last when the
    /// key is descending. A missing or empty entry compares values.
    pub marks: Vec<Option<SortMark>>,
    /// The keys that take texts that read as numbers for those numbers.
    pub texts_as_numbers: Vec<bool>,
    /// The rows are sorted, but a table or a filter keeps the sort that it remembers: `Range.Sort` and the `Sort` of a
    /// worksheet (Excel 16.0.20729).
    pub unremembered: bool,
}

/// What the rows of a color or icon key show. Colors are texts such as `#FF0000`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SortMark {
    /// This fill, a conditional one included, or none.
    Fill(Option<String>),
    /// This font color, a conditional one included.
    Font(Option<String>),
    /// The icon of a conditional format: the name of its set and its place there, from zero.
    Icon(Option<(String, usize)>),
}

/// What `mark` looks at.
fn mark_kind(mark: &SortMark) -> MarkKind {
    match mark {
        SortMark::Fill(_) => MarkKind::Fill,
        SortMark::Font(_) => MarkKind::Font,
        SortMark::Icon(_) => MarkKind::Icon,
    }
}

/// Whether a cell that shows `shown` is one of those `mark` puts first.
fn mark_shown(mark: &SortMark, shown: &crate::filter::CellMark) -> bool {
    use crate::filter::CellMark;
    match (mark, shown) {
        (SortMark::Fill(wanted) | SortMark::Font(wanted), CellMark::Color(shown)) => match (wanted, shown) {
            (Some(wanted), Some(shown)) => wanted.eq_ignore_ascii_case(shown),
            (wanted, shown) => wanted.is_none() && shown.is_none(),
        },
        (SortMark::Icon(wanted), CellMark::Icon(shown)) => wanted == shown,
        _ => false,
    }
}

impl SortOptions {
    fn mark(&self, key: usize) -> Option<&SortMark> {
        self.marks.get(key)?.as_ref()
    }
}

/// Change to a worksheet or its tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SheetChange {
    /// Append a worksheet.
    Add {
        /// Name of the new worksheet.
        name: String,
    },
    /// Append a chart sheet (dc-oxh8w.23); its chart is created by a `ChartCreateEmpty` or `ChartMove` command.
    AddChart {
        /// Name of the new chart sheet.
        name: String,
    },
    /// Rename the selected worksheet.
    Rename {
        /// New worksheet name.
        name: String,
    },
    /// Change the selected worksheet's tab position.
    Move {
        /// One-based destination position in workbook sheet order.
        position: u32,
    },
    /// Remove the selected worksheet.
    Remove,
    /// Hide the selected worksheet.
    Hide,
    /// Make the selected worksheet visible.
    Show,
    /// Set the worksheet's visibility, including very hidden (`Worksheet.Visible`, dc-oxh8w.47).
    SetVisibility(SheetVisibility),
    /// Set the color of the sheet's tab; `None` is No Color.
    SetTabColor(Option<calc_doc_model::StyleColor>),
}

/// Edit to a worksheet's conditional formatting rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConditionalChange {
    /// Add a cell, formula, statistical or duplicate condition with its format.
    Condition {
        /// Rule kind understood by the conditional formatting builder.
        kind: String,
        /// Worksheet ranges to which the rule applies, expressed as reference text.
        applies: String,
        /// Solid fill color as an RGB string.
        color: String,
        /// Formula or operand text in the order required by the rule.
        formulas: Vec<String>,
        /// Comparison operator for rules that take one.
        operator: String,
        /// Threshold used by ranking rules.
        rank: u32,
        /// Whether a ranking threshold is interpreted as a percentage.
        percent: bool,
        /// Whether a match stops evaluation of lower-priority rules.
        stop: bool,
        /// The rest of the rule's format. `color` gives its fill, and a number format gets its id here.
        format: Box<calc_doc_model::DifferentialFormat>,
    },
    /// Append a preset rule with a solid fill.
    Add {
        /// Rule kind understood by the conditional formatting builder.
        kind: String,
        /// Worksheet ranges to which the rule applies, expressed as reference text.
        applies: String,
        /// Solid fill color as an RGB string.
        color: String,
    },
    /// Add a color scale, data bar or icon set.
    Visual {
        /// Worksheet ranges to which the rule applies, expressed as reference text.
        applies: String,
        /// What the rule draws and from which values.
        rule: calc_doc::VisualRule,
    },
    /// Change the selected rule's ranges, formulas and stop behavior.
    Update {
        /// Worksheet ranges to which the rule applies, expressed as reference text.
        applies: String,
        /// Formula or operand text in the order required by the rule.
        formulas: Vec<String>,
        /// Whether a match stops evaluation of lower-priority rules.
        stop: bool,
        /// The rule's new format, or `None` to keep the one it has. A number format gets its id here.
        format: Option<Box<calc_doc_model::DifferentialFormat>>,
    },
    /// Move the selected rule in priority order.
    Move {
        /// Whether to move toward higher priority.
        up: bool,
    },
    /// Add a rule above the others, as Excel's New Rule does. A macro's `FormatConditions.Add` puts it below them.
    First(Box<ConditionalChange>),
    /// Put another condition or visual in the place of the selected rule, which keeps its priority, its format and
    /// whether it stops.
    Replace(Box<ConditionalChange>),
    /// Keep the rules at these source indices, in the requested priority order.
    /// Rules whose indices are omitted are removed in the same edit.
    Arrange { order: Vec<u32> },
    /// Delete the selected rule.
    Remove,
    /// Give the selected rule priority `rank` (1 = highest) in the worksheet's list, the others keeping their order
    /// (`FormatCondition.Priority`, `SetFirstPriority`, `SetLastPriority`; dc-oxh8w.62).
    Priority {
        /// The rule's new 1-based position in priority order.
        rank: u32,
    },
    /// Replace the differential format (`dxf`) the selected rule applies: what a macro sets through
    /// `FormatCondition.Interior` and `.Font` (dc-tqcvu). The rule must own its format; one shared with
    /// another rule is refused rather than changed under that rule.
    Format {
        /// The rule's new differential format.
        dxf: Box<calc_doc_model::DifferentialFormat>,
    },
}
/// The workbook's styles with `dxf` as the format of rule `i`. The rule gets a format of its own when the one it
/// has came with the file or belongs to another rule as well.
fn set_rule_format(
    host: &HostState,
    sheet: SheetId,
    rules: &mut [calc_doc_model::ConditionalRuleSource],
    i: usize,
    current: Option<u32>,
    dxf: calc_doc_model::DifferentialFormat,
) -> Result<calc_doc_model::StyleTable, String> {
    let mut styles = (**host.styles()).clone();
    let needs_copy = match current {
        None => true,
        Some(id) => {
            let shared_on_current = rules.iter().enumerate().any(|(n, other)| {
                n != i
                    && crate::conditional_rule(other)
                        .map(|r| r.dxf == current)
                        .unwrap_or(true)
            });
            let shared_on_other_sheet = host
                .model()
                .sheets()
                .iter()
                .filter(|other_sheet| other_sheet.id() != sheet)
                .any(|other_sheet| {
                    host.model()
                        .definitions()
                        .conditional_rules(other_sheet.id())
                        .iter()
                        .any(|other| {
                            crate::conditional_rule(other)
                                .map(|r| r.dxf == current)
                                .unwrap_or(true)
                        })
                });
            (id as usize) < host.loaded().styles().differential_formats.len()
                || shared_on_current
                || shared_on_other_sheet
                || used_beside_rules(host, id)
        }
    };
    if needs_copy {
        let new_id = u32::try_from(styles.differential_formats.len())
            .map_err(|_| "Too many differential formats")?;
        styles.differential_formats.push(dxf);
        rules[i] = calc_doc::conditional_with_dxf(&rules[i], new_id)?;
    } else {
        let id = current.unwrap() as usize;
        *styles
            .differential_formats
            .get_mut(id)
            .ok_or("The rule's format is missing from the styles part")? = dxf;
    }
    rules[i].authored = true;
    Ok(styles)
}

/// Whether a filter by color, a table or a table style takes the differential format `id`.
fn used_beside_rules(host: &HostState, id: u32) -> bool {
    let definitions = host.model().definitions();
    let tables = definitions.tables();
    tables
        .iter()
        .filter_map(|table| table.filter.as_ref())
        .chain(definitions.auto_filters().map(|(_, filter)| filter))
        .flat_map(|filter| filter.columns.values())
        .any(|criteria| matches!(criteria, calc_doc_model::FilterCriteria::Color { dxf_id, .. } if *dxf_id == id))
        || tables.iter().flat_map(|table| &table.sorted).chain(definitions.auto_filters().flat_map(|(_, filter)| &filter.sorted))
            .any(|key| key.format() == Some(id))
        || tables.iter().any(|table| table.column_formats.contains(&Some(id)))
        || host
            .styles()
            .table_styles
            .iter()
            .flat_map(|styles| &styles.custom)
            .flat_map(|style| &style.elements)
            .any(|element| element.format == Some(id))
}

fn solid_conditional_fill(color: calc_doc_model::StyleColor) -> calc_doc_model::Fill {
    calc_doc_model::Fill {
        pattern_type: Some("solid".into()),
        // Excel takes a differential format's solid fill from bgColor.
        bg_color: Some(color),
        ..Default::default()
    }
}

/// The solid fill of a conditional format, from six hexadecimal digits; none for empty text.
pub fn conditional_fill(rgb: &str) -> Result<Option<calc_doc_model::Fill>, String> {
    Ok(crate::format::color(rgb)?.map(solid_conditional_fill))
}

/// `code` as a differential format holds it, under the id the workbook already gives it, or the next free one.
pub(crate) fn differential_number_format(
    styles: &calc_doc_model::StyleTable,
    code: &str,
) -> calc_doc_model::NumberFormat {
    let id = (0..=163)
        .find(|n| {
            calc_doc_model::builtin_number_format(*n).is_some_and(|c| {
                c == code
                    || (c.eq_ignore_ascii_case("general")
                        && code.eq_ignore_ascii_case("general"))
            })
        })
        .or_else(|| {
            styles
                .differential_formats
                .iter()
                .filter_map(|d| d.number_format.as_ref())
                .find(|n| n.code == code)
                .map(|n| n.id)
        })
        .or_else(|| {
            styles
                .number_formats
                .iter()
                .find(|n| n.code == code)
                .map(|n| n.id)
        })
        .unwrap_or_else(|| {
            styles
                .differential_formats
                .iter()
                .filter_map(|d| d.number_format.as_ref().map(|n| n.id))
                .chain(styles.number_formats.iter().map(|n| n.id))
                .max()
                .unwrap_or(163)
                .max(163)
                .saturating_add(1)
        });
    calc_doc_model::NumberFormat { id, code: code.to_owned() }
}

/// Edit to the workbook's named cell styles (dc-orxz0, dc-lj4j5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StyleChange {
    /// Give the workbook's theme these colors and typefaces (`ThemeColor.RGB`, `ThemeFont.Name`).
    Theme(calc_doc_model::ThemeLooks),
    /// Give the workbook's palette these 56 colors as `RRGGBB`, or none of its own (`Workbook.Colors`, `ResetColors`).
    Palette(Option<Vec<String>>),
    /// Add a named style whose format copies Normal or the cell format `based_on` (`Styles.Add`).
    Add {
        /// The new style's name (ww21: Excel accepts the empty string too).
        name: String,
        /// Optional `cell_formats` index from `BasedOn:=Range`.
        based_on: Option<u32>,
        /// The parts of the format that the style sets; those the copied format sets when `None`.
        parts: Option<calc_session_types::StyleParts>,
    },
    /// Delete a style; cells using it revert to Normal (ww21).
    Remove {
        /// Position among the workbook's named styles.
        index: u32,
    },
    /// Set a boolean property (`WrapText`, `ShrinkToFit`, `Locked`, `FormulaHidden`) of a style
    /// (dc-lj4j5).
    Flag {
        /// Position among the workbook's named styles.
        index: u32,
        /// The Excel member name.
        member: String,
        /// The new value.
        value: bool,
    },
    /// Set the direction of a style's text: 1 from left to right, 2 from right to left, 0 by the text itself.
    ReadingOrder {
        /// Position among the workbook's named styles.
        index: u32,
        /// The new direction.
        order: u8,
    },
    /// Set alignment properties of a style and of the cells that have it (dc-lj4j5).
    Alignment {
        /// Position among the workbook's named styles.
        index: u32,
        /// Horizontal alignment keyword.
        horizontal: Option<String>,
        /// Vertical alignment keyword.
        vertical: Option<String>,
        /// Indentation level 0..=15.
        indent: Option<u16>,
        /// Text rotation -90..=90 or 255.
        rotation: Option<i16>,
    },
    /// Set font properties of a style and of the cells that have it (dc-lj4j5).
    Font {
        /// Position among the workbook's named styles.
        index: u32,
        /// Font fields to update.
        patch: Box<crate::FormatPatch>,
    },
    /// Set interior fill properties of a style and of the cells that have it (dc-lj4j5).
    Interior {
        /// Position among the workbook's named styles.
        index: u32,
        /// Interior fill fields to update.
        patch: crate::InteriorPatch,
    },
    /// Set the number format of a style and of the cells that have it (dc-lj4j5).
    NumberFormat {
        /// Position among the workbook's named styles.
        index: u32,
        /// Excel number format code.
        code: String,
    },
    /// Set borders of a style and of the cells that have it.
    Border {
        /// Position among the workbook's named styles.
        index: u32,
        /// The edges that change.
        edges: Box<crate::EdgesPatch>,
    },
    /// Whether the style has a part of the format (`Style.IncludeFont` and its like).
    Part {
        /// Position among the workbook's named styles.
        index: u32,
        /// The Excel member name.
        member: String,
        /// The new value.
        on: bool,
    },
}

/// Authored workbook commands submitted through [`crate::HostSession::dispatch`].
///
/// Add a worksheet to an in-memory workbook and check the new sheet count.
///
/// ```
/// use std::sync::Arc;
/// use calc_host::{
///     HostOptions, HostSession, MemorySource, OpenPolicy, SheetChange, SkinIntent,
///     WorkbookCommand, blank_package,
/// };
///
/// let mut session = HostSession::open(
///     Arc::new(MemorySource::new(blank_package())),
///     &OpenPolicy::default(),
///     HostOptions::default(),
/// ).unwrap();
/// let before = session.host().model().sheets().len();
/// let outcome = session.dispatch(SkinIntent::Command(WorkbookCommand::Sheet {
///     sheet: None,
///     change: SheetChange::Add { name: "Forecast".into() },
/// }));
/// assert!(outcome.accepted());
/// assert_eq!(session.host().model().sheets().len(), before + 1);
/// ```
/// One value field of a PivotTable layout change ([`WorkbookCommand::PivotSetLayout`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotValueField {
    /// The position of the pivot's value field this one keeps, with its number format and display settings, or
    /// `None` for a new value field.
    pub existing: Option<u32>,
    /// Zero-based source field index to aggregate.
    pub field: u32,
    /// Aggregation token such as `sum`, `count`, or `average`.
    pub subtotal: String,
    /// The caption; empty for Excel's default, `<Operation> of <field name>`.
    pub caption: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkbookCommand {
    /// Refresh the workbook's supported data sources and dependent model state.
    RefreshAll {
        /// Workbook revision against which this command was prepared.
        revision: u64,
    },
    /// Request a refresh of a named workbook connection.
    RefreshConnection {
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Name of the workbook connection.
        name: String,
    },
    /// Create a PivotTable with one row field and one value field.
    PivotCreate {
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Source area with field names in its first row.
        source: GridArea,
        /// Reference text for the upper-left cell of the PivotTable output.
        destination: String,
        /// Zero-based source field index for row labels.
        row: u32,
        /// Zero-based source field index to aggregate.
        value: u32,
        /// Aggregation token such as `sum`, `count`, or `average`.
        subtotal: String,
    },
    /// Create a PivotTable with ordered row, column and value fields.
    PivotCreateLayout {
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Source area with field names in its first row.
        source: GridArea,
        /// Reference text for the upper-left cell of the PivotTable output.
        destination: String,
        /// Zero-based source field indices for the row labels.
        rows: Vec<u32>,
        /// Zero-based source field indices for the column labels.
        columns: Vec<u32>,
        /// Pairs of zero-based source field index and aggregation token.
        values: Vec<(u32, String)>,
        /// Zero-based source field indices for the report filters, top to bottom; each shows (All).
        pages: Vec<u32>,
    },
    /// Refresh a PivotTable from its source.
    PivotRefresh {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
    },
    /// Recompute the PivotTable layout from its existing cache records.
    PivotSetLayout {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// Row field indices in display order. The value `-2` represents the data fields.
        rows: Vec<i32>,
        /// Column field indices in display order. The value `-2` represents the data fields.
        columns: Vec<i32>,
        /// Report filter (page) field indices, top to bottom. Each shows (All).
        pages: Vec<u32>,
        /// The value fields in display order, or `None` to keep the pivot's value fields as they are.
        values: Option<Vec<PivotValueField>>,
    },
    /// Move a PivotTable so that its first cell is at `destination` (Excel's `PivotTable.Location`).
    PivotMove {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// Reference text of the new first cell, including its sheet when needed.
        destination: String,
    },
    /// Set the PivotTable cache to retain zero unused items.
    PivotForgetMissingItems {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
    },
    /// Set the PivotTable cache's unused-item retention limit.
    PivotSetMissingItemsLimit {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// Explicit limit of zero or 32,500. Use `None` to clear the setting.
        limit: Option<u32>,
    },
    /// Change worksheet print settings.
    PageSetup {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Print settings edit.
        change: crate::PageSetupChange,
    },
    /// Add, change or delete one drawing object of a sheet (dc-piw0.3).
    Shape {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Drawing object edit.
        change: crate::ShapeChange,
    },
    /// Show or hide a Forms control through the worksheet's drawing collection.
    FormControlVisibility {
        /// Worksheet that owns the control.
        sheet: SheetId,
        /// ID of the control's drawing shape.
        id: u32,
        /// Whether the control is visible.
        visible: bool,
    },
    /// Add, change or delete a sparkline (dc-zjsg.7).
    Sparkline {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Sparkline edit.
        change: crate::SparklineChange,
    },
    /// Name and place a chart this session made (`ChartObject.Name`, `.Left/.Top/.Width/.Height`);
    /// positions in points, `None` keeps the value (dc-piw0.2).
    ChartFrame {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// New drawing name, or `None` to preserve it.
        name: Option<String>,
        /// Left, top, width and height in points, or `None` to preserve them.
        place: Option<[crate::Points; 4]>,
    },
    /// A chart without data at a place in points (`ChartObjects.Add`, `Shapes.AddChart2`); the
    /// drawing identity is the next free one of the sheet (dc-piw0.2).
    ChartCreateEmpty {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Chart type identifier.
        kind: String,
        /// Left, top, width and height in points.
        place: [crate::Points; 4],
        /// `Some`: the chart has this title (`AddChart2`); `None`: no title.
        title: Option<String>,
        /// Whether the chart starts with a visible legend.
        legend: bool,
        /// The first `c16:uniqueId` counter of the chart's series (Excel Q17/Q18: 0 for `AddChart2`; for
        /// `ChartObjects.Add` the series count of Excel's automatic source at Add time).
        unique_start: u32,
    },
    /// `Chart.Location`: a chart this session made moves to another sheet (dc-oxh8w.23): onto a chart sheet
    /// (an absolute frame) or onto a worksheet at `place` in points (left, top, width, height).
    ChartMove {
        /// Sheet that holds the chart now.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the chart.
        part: String,
        /// The sheet that holds it afterwards.
        to: SheetId,
        /// Left, top, width and height in points on a worksheet; ignored for a chart sheet.
        place: [crate::Points; 4],
    },
    /// `Chart.SetSourceData`: the series of a chart this session made. `rows`: series run along rows.
    /// `headers`: how many leading cells of each series hold its name (a range when more than one);
    /// `categories`: how many leading series lines (rows when `rows`) hold the categories.
    ChartSource {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// New source range.
        area: GridArea,
        /// Whether each series runs along a row. Otherwise series run along columns.
        rows: bool,
        /// Number of leading cells in each series that supply its name.
        headers: u32,
        /// Number of leading series lines that supply category labels.
        categories: u32,
    },
    /// Create a chart from a worksheet range.
    ChartCreate {
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Range supplying the chart data and any labels.
        area: GridArea,
        /// Chart type identifier.
        kind: String,
        /// Whether each series runs along a row. Otherwise series run along columns.
        rows: bool,
        /// Whether the source includes series names.
        headers: bool,
        /// Whether the source includes category labels.
        categories: bool,
    },
    /// Set the fill of a chart's chart area or plot area (dc-oxh8w.31).
    ChartAreaStyle {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// The plot area (`true`) or the chart area (`false`).
        plot_area: bool,
        /// Six-digit RGB color, or `None` for the chart's own.
        fill: Option<String>,
    },
    /// Set the outline of a chart's chart area or plot area (dc-oxh8w.61).
    ChartAreaBorder {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// The plot area (`true`) or the chart area (`false`).
        plot_area: bool,
        /// The outline the area has afterwards.
        border: calc_doc_model::ChartBorder,
    },
    /// Change the color of a chart series.
    ChartSeriesStyle {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// Zero-based position of the plot within the chart.
        plot: u32,
        /// Series index stored in the chart.
        series: u32,
        /// Six-digit RGB color, or `None` for automatic coloring.
        fill: Option<String>,
    },
    /// Set the outline of a chart series (dc-oxh8w.67).
    ChartSeriesBorder {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// Zero-based position of the plot within the chart.
        plot: u32,
        /// Series index stored in the chart.
        series: u32,
        /// The outline the series has afterwards.
        border: calc_doc_model::ChartBorder,
    },
    /// Set what a series' data labels show (dc-oxh8w.18); `None` removes the series' own labels.
    ChartSeriesLabels {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// Zero-based position of the plot within the chart.
        plot: u32,
        /// Series index stored in the chart.
        series: u32,
        /// The labels the series states (`None`: it states none and follows its plot).
        labels: Option<calc_doc_model::ChartLabels>,
    },
    /// Change the text style of a chart element.
    ChartElementTextStyle {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// Identifier of the chart element to edit.
        target: String,
        /// Text styling for the selected element.
        style: calc_doc_model::ChartTextStyle,
    },
    /// Change the default text style of a chart.
    ChartTextStyle {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// Default text styling for the chart.
        style: calc_doc_model::ChartTextStyle,
    },
    /// Change the chart type of a plot.
    ChartType {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// Zero-based position of the plot within the chart.
        plot: u32,
        /// New chart type identifier.
        kind: String,
        /// Whether to stack series for the selected type.
        stacked: bool,
    },
    /// Set the legend position.
    ChartLegend {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// Legend position token. Use `l`, `r`, `t`, `b`, or `tr`.
        position: String,
    },
    /// Set or clear logarithmic scaling on a value axis.
    ChartLogAxis {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// Chart axis ID.
        axis: u32,
        /// Logarithm base as numeric text, or `None` for linear scaling.
        base: Option<String>,
    },
    /// Set the limits, major interval and direction of a value axis.
    ChartAxis {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// Chart axis ID.
        axis: u32,
        /// Finite minimum as numeric text, or `None` for automatic scaling.
        minimum: Option<String>,
        /// Finite maximum as numeric text, or `None` for automatic scaling.
        maximum: Option<String>,
        /// Major interval as numeric text, or `None` for automatic spacing.
        major_unit: Option<String>,
        /// Whether values run in reverse order along the axis.
        reversed: bool,
    },
    /// Set an axis's title text and tick-label number format (dc-oxh8w.12).
    ChartAxisLabels {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// Chart axis ID.
        axis: u32,
        /// Whether `title` replaces the axis title (`None` there removes it).
        set_title: bool,
        /// The literal axis title text.
        title: Option<String>,
        /// Whether `number_format` replaces the tick-label format (`None` there links it to the source).
        set_number_format: bool,
        /// The tick-label number format code.
        number_format: Option<String>,
    },
    /// Add, edit or remove a series from a plot.
    ChartSeries {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// Zero-based position of the plot within the chart.
        plot: u32,
        /// Existing chart series index, or `None` to add a series.
        series: Option<u32>,
        /// Optional series name text.
        name: Option<String>,
        /// Optional source edit for the categories or X values.
        categories: Option<ChartSeriesSource>,
        /// Optional source edit for the series values.
        values: Option<ChartSeriesSource>,
        /// Whether to remove the identified series.
        remove: bool,
    },
    /// Change the title or legend visibility of a chart.
    ChartProperties {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// New title text when `set_title` is true. Use `None` to clear it.
        title: Option<String>,
        /// Whether to apply the title edit.
        set_title: bool,
        /// New legend visibility, or `None` to preserve it.
        legend: Option<bool>,
    },
    /// Show or hide an embedded chart frame (`ChartObject.Visible`, dc-oxh8w.3).
    ChartFrameVisible {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// Whether the chart frame is visible.
        visible: bool,
    },
    /// Choose whether chart series read only visible source cells (dc-oxh8w.3).
    ChartPlotVisibleOnly {
        /// Worksheet that owns the chart.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the chart.
        part: String,
        /// Whether hidden source cells are excluded.
        visible_only: bool,
    },
    /// Show or hide one chart axis (`Chart.HasAxis` put, dc-oxh8w.3).
    ChartAxisVisible {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// Chart axis ID.
        axis: u32,
        /// Whether the axis is visible (`c:delete` 0) rather than deleted (`c:delete` 1).
        visible: bool,
        /// Optional updated `c:axPos` token (e.g. `t` when enabling a combination secondary category axis).
        position: Option<String>,
    },
    /// Filter or unfilter one chart series (`Series.IsFiltered`, dc-oxh8w.3).
    ChartSeriesFiltered {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// Zero-based place of the series across the chart's plots.
        series_place: u32,
        /// Whether the series is filtered out of `SeriesCollection` and rendering.
        filtered: bool,
    },
    /// Append the worksheets of an OOXML template as one undoable transaction.
    InsertTemplate {
        /// OOXML template package bytes.
        bytes: std::sync::Arc<[u8]>,
        /// Optional template name.
        name: Option<String>,
        /// Workbook revision against which this command was prepared.
        revision: u64,
    },
    /// Apply a review action at a worksheet cell.
    ReviewAction {
        /// Cell to which the review entry is attached.
        at: CellKey,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Review operation to apply.
        action: crate::ReviewAction,
    },
    /// Replace the text of an existing review entry.
    Review {
        /// Cell to which the review entry is attached.
        at: CellKey,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Index of the review entry to edit.
        index: u32,
        /// Replacement text.
        text: String,
    },
    /// Apply a defined-name edit.
    Name(crate::NameEdit),
    /// Change the filter for a worksheet table.
    TableFilter {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Package part path identifying the target.
        part: String,
        /// Filter edit for the identified table.
        change: crate::FilterChange,
    },
    /// Apply a worksheet table edit.
    Table {
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Table operation to apply.
        change: crate::TableChange,
    },
    /// Change the worksheet's range filter.
    AutoFilter {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Worksheet range-filter edit.
        change: crate::FilterChange,
    },
    /// Apply direct formatting to the specified ranges.
    FormatCells {
        /// Ranges receiving the formatting.
        areas: Vec<GridArea>,
        /// Formatting properties to change.
        patch: crate::FormatPatch,
    },
    /// Merge the ranges (each row of them separately with `across`).
    MergeCells {
        /// Ranges to merge.
        areas: Vec<GridArea>,
        /// Merge each row of a range separately.
        across: bool,
    },
    /// Unmerge every merged area meeting the ranges.
    UnmergeCells {
        /// Ranges to unmerge.
        areas: Vec<GridArea>,
    },
    /// Apply a worksheet tab change.
    Sheet {
        /// Target worksheet ID for an existing tab.
        sheet: Option<SheetId>,
        /// Worksheet operation to apply.
        change: SheetChange,
    },
    /// Change a worksheet's row or column outline.
    Outline {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Whether the outline covers rows. Otherwise it covers columns.
        rows: bool,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Outline operation to apply.
        change: crate::OutlineChange,
    },
    /// Change the size or visibility of consecutive rows or columns.
    AxisFormat {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Whether to format rows. Otherwise format columns.
        rows: bool,
        /// One-based index of the first affected row or column.
        first: u32,
        /// Number of consecutive rows or columns to format.
        count: u32,
        /// Row height in points or column width in characters, encoded as binary64 bits.
        /// Zero hides the bands. A positive size shows them unless `hidden` overrides it.
        /// Use `None` to preserve sizes.
        size_bits: Option<u64>,
        /// Explicit hidden state. Use `None` to leave visibility to the size edit.
        hidden: Option<bool>,
    },
    /// Apply content-fit sizes while preserving each band's visibility.
    FitContents {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Whether to resize rows. Otherwise resize columns.
        rows: bool,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Pairs of band index and fitted size encoded as binary64 bits.
        sizes: Vec<(u32, u64)>,
    },
    /// Set the number of leading rows and columns that stay visible while scrolling.
    FreezePanes {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Number of leading rows to freeze.
        rows: u32,
        /// Number of leading columns to freeze.
        columns: u32,
    },
    /// Set the worksheet's split panes. Zero in both dimensions clears an existing split.
    SplitPanes {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Horizontal split position in twentieths of a point, encoded as binary64 bits.
        x: u64,
        /// Vertical split position in twentieths of a point, encoded as binary64 bits.
        y: u64,
        /// Row coordinate of the split's top-left visible cell.
        row: u32,
        /// Column coordinate of the split's top-left visible cell.
        column: u32,
    },
    /// Add or delete a named cell style.
    StyleTable {
        /// What to do with the style table.
        change: StyleChange,
    },
    /// Apply a conditional formatting edit on a worksheet.
    Conditional {
        /// Worksheet that owns the target.
        sheet: SheetId,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Rule index for an edit to an existing rule.
        index: Option<u32>,
        /// Conditional formatting operation to apply.
        change: ConditionalChange,
    },
    /// Replace matching cell content.
    Replace {
        /// Search criteria and scope.
        options: crate::search::SearchOptions,
        /// Text to substitute for each match.
        replacement: String,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Restrict replacement to this cell, or use `None` to replace throughout the search scope.
        only: Option<CellKey>,
    },
    /// Sort rows by ordered column keys with optional text comparison settings.
    SortRowsWithOptions {
        /// Range whose rows will be sorted.
        area: GridArea,
        /// Sort keys in comparison priority order.
        keys: Vec<SortKey>,
        /// Whether the first row stays in place as a header.
        header: bool,
        /// Workbook revision against which this command was prepared.
        revision: u64,
        /// Text comparison options.
        options: SortOptions,
    },
    /// Sort rows by ordered column keys using the default options.
    SortRows {
        /// Range whose rows will be sorted.
        area: GridArea,
        /// Sort keys in comparison priority order.
        keys: Vec<SortKey>,
        /// Whether the first row stays in place as a header.
        header: bool,
        /// Workbook revision against which this command was prepared.
        revision: u64,
    },
    /// Apply a prepared paste plan.
    Paste(crate::paste::PastePlan),
    /// Insert or delete cells and shift neighboring cells along the selected axis.
    ShiftCells {
        /// Range selecting the cells to insert or delete.
        area: GridArea,
        /// Whether to shift along rows. Otherwise shift along columns.
        down: bool,
        /// Whether to insert cells. Otherwise delete cells.
        insert: bool,
        /// Whether inserted cells take their format from the cells right of or below them (Excel's
        /// xlFormatFromRightOrBelow) instead of the left or above.
        from_after: bool,
    },
}

pub(crate) fn prepare(
    host: &HostState,
    keys: &mut BTreeSet<SheetKey>,
    command: WorkbookCommand,
) -> Result<Vec<CellEdit>, String> {
    match command {
        WorkbookCommand::RefreshConnection { revision, name } => {
            if revision != host.revision().get() {
                return Err(
                    "The workbook changed before refreshing the connection (dc-8wp)".into(),
                );
            }
            let model = host
                .model()
                .definitions()
                .data_model()
                .ok_or("The workbook has no data model (dc-8wp)")?;
            if model
                .model_connection
                .as_ref()
                .is_none_or(|held| !calc_value::workbook_names_equal(held, &name))
            {
                return Err("Refreshing this connection is not modelled (dc-8wp.21)".into());
            }
            // Excel's model-connection refresh leaves the snapshot unchanged; Refresh All updates it.
            Ok(Vec::new())
        }
        WorkbookCommand::RefreshAll { revision } => {
            if host
                .model()
                .definitions()
                .data_model()
                .is_some_and(|model| !model.other_connections.is_empty())
            {
                crate::query::prepare_text_refresh(host, revision)
            } else {
                crate::facts::prepare_model_refresh(host, revision)
            }
        }
        WorkbookCommand::PivotCreate {
            revision,
            source,
            destination,
            row,
            value,
            subtotal,
        } => crate::pivot::prepare_create(
            host,
            revision,
            source,
            &destination,
            row,
            value,
            &subtotal,
        ),
        WorkbookCommand::PivotCreateLayout {
            revision,
            source,
            destination,
            rows,
            columns,
            values,
            pages,
        } => crate::pivot::prepare_create_layout(
            host,
            revision,
            &source.into(),
            crate::pivot::PivotPlace::At(&destination),
            &rows,
            &columns,
            &values,
            &pages,
            None,
        ),
        WorkbookCommand::PivotRefresh {
            sheet,
            revision,
            part,
        } => crate::pivot::prepare_refresh(host, sheet, revision, &part),
        WorkbookCommand::PivotSetLayout {
            sheet,
            revision,
            part,
            rows,
            columns,
            pages,
            values,
        } => crate::pivot::prepare_set_layout(
            host, sheet, revision, &part, rows, columns, pages, values,
        ),
        WorkbookCommand::PivotMove {
            sheet,
            revision,
            part,
            destination,
        } => crate::pivot::prepare_move(host, sheet, revision, &part, &destination),
        WorkbookCommand::PivotForgetMissingItems {
            sheet,
            revision,
            part,
        } => crate::pivot::prepare_forget_missing_items(host, sheet, revision, &part),
        WorkbookCommand::PivotSetMissingItemsLimit {
            sheet,
            revision,
            part,
            limit,
        } => crate::pivot::prepare_missing_items_limit(host, sheet, revision, &part, limit),
        WorkbookCommand::PageSetup {
            sheet,
            revision,
            change,
        } => crate::page_setup::prepare(host, sheet, revision, change),
        WorkbookCommand::Shape {
            sheet,
            revision,
            change,
        } => crate::shapes::prepare(host, sheet, revision, change),
        WorkbookCommand::FormControlVisibility { sheet, id, visible } => {
            let mut controls = host.model().definitions().controls(sheet).to_vec();
            let control = controls.iter_mut().find(|control| control.id == id)
                .ok_or_else(|| "The form control no longer exists".to_owned())?;
            let hidden = !visible;
            if control.hidden == hidden {
                return Ok(Vec::new());
            }
            control.hidden = hidden;
            Ok(vec![CellEdit::Controls { sheet, controls }])
        }
        WorkbookCommand::Sparkline {
            sheet,
            revision,
            change,
        } => crate::sparklines::prepare(host, sheet, revision, change),
        WorkbookCommand::ChartFrame {
            sheet,
            revision,
            part,
            name,
            place,
        } => crate::chart::prepare_frame(host, sheet, revision, &part, name, place),
        WorkbookCommand::ChartMove {
            sheet,
            revision,
            part,
            to,
            place,
        } => crate::chart::prepare_move(
            host,
            sheet,
            revision,
            &part,
            to,
            place.map(crate::Points::get),
        ),
        WorkbookCommand::ChartCreateEmpty {
            sheet,
            revision,
            kind,
            place,
            title,
            legend,
            unique_start,
        } => {
            let [left, top, width, height] = place.map(crate::Points::get);
            if ![left, top, width, height]
                .into_iter()
                .all(|v| v.is_finite() && (0.0..=1.0e7).contains(&v))
                || width < 0.0
                || height < 0.0
            {
                return Err("Use a position and a size on the worksheet (dc-piw0)".into());
            }
            let id = host.next_drawing_id(sheet);
            crate::chart::prepare_create_empty(
                host,
                sheet,
                revision,
                &kind,
                crate::chart::NewChart {
                    anchor: if crate::chart::is_chart_sheet(host, sheet) {
                        crate::chart::CHART_SHEET_FRAME
                    } else {
                        calc_doc_model::ChartAnchor::TwoCell {
                            from: host.point_at(sheet, left, top),
                            to: host.point_at(sheet, left + width, top + height),
                        }
                    },
                    drawing_id: Some(id),
                    unique_start,
                    auto_title_deleted: false,
                    title,
                    legend,
                    styled: false,
                },
            )
        }
        WorkbookCommand::ChartSource {
            sheet,
            revision,
            part,
            area,
            rows,
            headers,
            categories,
        } => crate::chart::prepare_set_source(
            host, sheet, revision, &part, area, rows, headers, categories,
        ),
        WorkbookCommand::ChartCreate {
            revision,
            area,
            kind,
            rows,
            headers,
            categories,
        } => crate::chart::prepare_create(host, revision, area, &kind, rows, headers, categories),
        WorkbookCommand::ChartAreaStyle {
            sheet,
            revision,
            part,
            plot_area,
            fill,
        } => crate::chart::prepare_area_style(host, sheet, revision, &part, plot_area, fill),
        WorkbookCommand::ChartAreaBorder {
            sheet,
            revision,
            part,
            plot_area,
            border,
        } => crate::chart::prepare_area_border(host, sheet, revision, &part, plot_area, border),
        WorkbookCommand::ChartSeriesStyle {
            sheet,
            revision,
            part,
            plot,
            series,
            fill,
        } => crate::chart::prepare_series_style(host, sheet, revision, &part, plot, series, fill),
        WorkbookCommand::ChartSeriesBorder {
            sheet,
            revision,
            part,
            plot,
            series,
            border,
        } => {
            crate::chart::prepare_series_border(host, sheet, revision, &part, plot, series, border)
        }
        WorkbookCommand::ChartSeriesLabels {
            sheet,
            revision,
            part,
            plot,
            series,
            labels,
        } => {
            crate::chart::prepare_series_labels(host, sheet, revision, &part, plot, series, labels)
        }
        WorkbookCommand::ChartElementTextStyle {
            sheet,
            revision,
            part,
            target,
            style,
        } => crate::chart::prepare_element_text_style(host, sheet, revision, &part, &target, style),
        WorkbookCommand::ChartTextStyle {
            sheet,
            revision,
            part,
            style,
        } => crate::chart::prepare_text_style(host, sheet, revision, &part, style),
        WorkbookCommand::ChartType {
            sheet,
            revision,
            part,
            plot,
            kind,
            stacked,
        } => crate::chart::prepare_type(host, sheet, revision, &part, plot, &kind, stacked),
        WorkbookCommand::ChartLegend {
            sheet,
            revision,
            part,
            position,
        } => crate::chart::prepare_legend(host, sheet, revision, &part, &position),
        WorkbookCommand::ChartLogAxis {
            sheet,
            revision,
            part,
            axis,
            base,
        } => crate::chart::prepare_log_axis(host, sheet, revision, &part, axis, base),
        WorkbookCommand::ChartAxis {
            sheet,
            revision,
            part,
            axis,
            minimum,
            maximum,
            major_unit,
            reversed,
        } => crate::chart::prepare_axis(
            host, sheet, revision, &part, axis, minimum, maximum, major_unit, reversed,
        ),
        WorkbookCommand::ChartAxisLabels {
            sheet,
            revision,
            part,
            axis,
            set_title,
            title,
            set_number_format,
            number_format,
        } => crate::chart::prepare_axis_labels(
            host,
            sheet,
            revision,
            &part,
            axis,
            set_title.then_some(title),
            set_number_format.then_some(number_format),
        ),
        WorkbookCommand::ChartSeries {
            sheet,
            revision,
            part,
            plot,
            series,
            name,
            categories,
            values,
            remove,
        } => crate::chart::prepare_series(
            host, sheet, revision, &part, plot, series, name, categories, values, remove,
        ),
        WorkbookCommand::ChartProperties {
            sheet,
            revision,
            part,
            title,
            set_title,
            legend,
        } => {
            crate::chart::prepare_properties(host, sheet, revision, &part, title, set_title, legend)
        }
        WorkbookCommand::ChartFrameVisible {
            sheet,
            revision,
            part,
            visible,
        } => crate::chart::prepare_frame_visible(host, sheet, revision, &part, visible),
        WorkbookCommand::ChartPlotVisibleOnly {
            sheet,
            revision,
            part,
            visible_only,
        } => crate::chart::prepare_plot_visible_only(host, sheet, revision, &part, visible_only),
        WorkbookCommand::ChartAxisVisible {
            sheet,
            revision,
            part,
            axis,
            visible,
            position,
        } => crate::chart::prepare_axis_visible(
            host,
            sheet,
            revision,
            &part,
            axis,
            visible,
            position,
        ),
        WorkbookCommand::ChartSeriesFiltered {
            sheet,
            revision,
            part,
            series_place,
            filtered,
        } => crate::chart::prepare_series_filtered(
            host,
            sheet,
            revision,
            &part,
            series_place,
            filtered,
        ),
        WorkbookCommand::InsertTemplate { .. } => {
            Err("Template insertion must use the session transaction (dc-bctq)".into())
        }
        WorkbookCommand::ReviewAction {
            at,
            revision,
            action,
        } => crate::review::prepare(host, at, revision, action),
        WorkbookCommand::Review {
            at,
            revision,
            index,
            text,
        } => crate::review::prepare(
            host,
            at,
            revision,
            crate::ReviewAction::Edit { index, text },
        ),

        WorkbookCommand::Outline {
            sheet,
            rows,
            revision,
            change,
        } => crate::outline::prepare(host, sheet, rows, revision, change),
        WorkbookCommand::SplitPanes {
            sheet,
            revision,
            x,
            y,
            row,
            column,
        } => {
            if revision != host.revision().get() {
                return Err("The workbook changed before splitting (dc-971p.16)".into());
            }
            if host.model().sheet_by_id(sheet).is_none() {
                return Err("The worksheet no longer exists".into());
            }
            let (x, y) = (f64::from_bits(x), f64::from_bits(y));
            if x == 0.
                && y == 0.
                && !matches!(
                    host.model().definitions().pane_layout(sheet),
                    Some(calc_doc_model::PaneLayout::Split(_))
                )
            {
                return Ok(Vec::new());
            }
            let layout = if x == 0. && y == 0. {
                None
            } else {
                Some(calc_doc_model::PaneLayout::Split(
                    calc_doc_model::SplitPanes::new(x, y, row, column)
                        .ok_or("Invalid split position (dc-971p.16)")?,
                ))
            };
            Ok(vec![CellEdit::PaneLayout { sheet, layout }])
        }
        WorkbookCommand::TableFilter {
            sheet,
            revision,
            part,
            change,
        } => crate::filter::prepare_for(host, sheet, revision, Some(&part), change),
        WorkbookCommand::Table { revision, change } => {
            crate::tables::prepare(host, revision, change)
        }
        WorkbookCommand::AutoFilter {
            sheet,
            revision,
            change,
        } => crate::filter::prepare(host, sheet, revision, change),
        WorkbookCommand::SortRowsWithOptions {
            area,
            keys,
            header,
            revision,
            options,
        } => prepare_sort_rows(host, area, &keys, header, revision, &options),
        WorkbookCommand::SortRows {
            area,
            keys,
            header,
            revision,
        } => prepare_sort_rows(host, area, &keys, header, revision, &SortOptions::default()),
        WorkbookCommand::Name(edit) => crate::names::prepare(host, edit),
        WorkbookCommand::FormatCells { areas, patch } => {
            let mut edits = crate::format::prepare(host, &areas, &patch)?;
            crate::table_formats::follow_asked_formats(host, &areas, &mut edits)?;
            Ok(edits)
        }
        WorkbookCommand::MergeCells { areas, across } => {
            crate::merge::prepare_merge(host, &areas, across)
        }
        WorkbookCommand::UnmergeCells { areas } => crate::merge::prepare_unmerge(host, &areas),
        WorkbookCommand::Sheet { sheet, change } => sheet_edits(host, keys, sheet, change),
        WorkbookCommand::AxisFormat {
            sheet,
            rows,
            first,
            count,
            size_bits,
            hidden,
        } => axis_format_edits(host, sheet, rows, first, count, size_bits, hidden),
        WorkbookCommand::FitContents {
            sheet,
            rows,
            revision,
            sizes,
        } => {
            if revision != host.revision().get() {
                return Err("The workbook changed while fitting; try again".into());
            }
            if sizes.len() > 16384 {
                return Err("Fit at most 16384 rows or columns at once".into());
            }
            let axis = if rows { Axis::Rows } else { Axis::Columns };
            let mut formats = Vec::new();
            let mut seen = BTreeSet::new();
            for (index, size) in sizes {
                if !seen.insert(index) {
                    return Err("A fitted band was repeated".into());
                }
                let hidden = host
                    .model()
                    .definitions()
                    .axis_layouts()
                    .get(sheet, axis, index)
                    .hidden();
                formats.extend(axis_formats(
                    host,
                    sheet,
                    rows,
                    index,
                    1,
                    Some(size),
                    // A hidden column shows again once it is fitted (Excel 16.0.20729).
                    Some(hidden && rows),
                )?);
            }
            Ok(axis_edits_with_drawings(host, sheet, formats))
        }
        WorkbookCommand::FreezePanes {
            sheet,
            rows,
            columns,
        } => {
            if host.model().sheet_by_id(sheet).is_none() {
                return Err("The sheet is unavailable".into());
            }
            let panes = crate::FrozenPanes::new(rows, columns);
            if panes.is_none() && (rows != 0 || columns != 0) {
                return Err("The frozen boundary is outside the worksheet".into());
            }
            Ok(if panes == host.model().definitions().frozen_panes(sheet) {
                Vec::new()
            } else {
                vec![CellEdit::FrozenPanes { sheet, panes }]
            })
        }
        WorkbookCommand::Conditional {
            sheet,
            revision,
            index,
            change,
        } => conditional_edits(host, sheet, revision, index, change),
        WorkbookCommand::StyleTable { change } => style_table_edits(host, change),
        WorkbookCommand::Replace {
            options,
            replacement,
            revision,
            only,
        } => {
            if revision != host.revision().get() {
                return Err("The workbook changed; run Find again before replacing".into());
            }
            let edits = crate::search::replace_edits(host, &options, &replacement, only, crate::search::ReplacedBy::Person)?;
            if edits.is_empty() {
                return Err("No entries changed".into());
            }
            Ok(edits)
        }
        WorkbookCommand::Paste(plan) => plan.into_edits(host),
        WorkbookCommand::ShiftCells {
            area,
            down,
            insert,
            from_after,
        } => crate::shift::shift_cell_edits_from(host, area, down, insert, from_after),
    }
}

fn sheet_edits(
    host: &HostState,
    sheet_keys: &mut BTreeSet<SheetKey>,
    sheet: Option<SheetId>,
    change: SheetChange,
) -> Result<Vec<CellEdit>, String> {
    use SheetChange as C;
    let model = host.model();
    let id = sheet;
    let require = || {
        id.filter(|id| model.sheet_by_id(*id).is_some())
            .ok_or_else(|| "The worksheet is unavailable".to_owned())
    };
    let name = |text: String| -> Result<SheetName, String> {
        if text.eq_ignore_ascii_case("History") {
            return Err("History is reserved by Excel; choose another worksheet name".to_owned());
        }
        SheetName::new(crate::value::ExcelText::from_utf16_code_units(
            text.encode_utf16().collect(),
        ))
        .map_err(|e| e.to_string())
    };
    let edit = match change {
        C::Add { name: text } => {
            let key = (1u32..)
                .map(SheetKey::new)
                .find(|key| {
                    !sheet_keys.contains(key) && model.sheets().iter().all(|s| s.key() != *key)
                })
                .ok_or("No sheet keys remain")?;
            sheet_keys.insert(key);
            SheetEdit::Insert {
                key,
                name: name(text)?,
                position: std::num::NonZeroU32::new(model.sheets().len() as u32 + 1).unwrap(),
            }
        }
        C::AddChart { name: text } => {
            let key = (1u32..)
                .map(SheetKey::new)
                .find(|key| {
                    !sheet_keys.contains(key) && model.sheets().iter().all(|s| s.key() != *key)
                })
                .ok_or("No sheet keys remain")?;
            sheet_keys.insert(key);
            SheetEdit::InsertChartSheet {
                key,
                name: name(text)?,
                position: std::num::NonZeroU32::new(model.sheets().len() as u32 + 1).unwrap(),
            }
        }
        C::Rename { name: text } => SheetEdit::Rename {
            sheet: require()?,
            name: name(text)?,
        },
        C::Move { position } => {
            if position == 0 || position as usize > model.sheets().len() {
                return Err("Choose a worksheet position in the workbook".to_owned());
            }
            SheetEdit::Move {
                sheet: require()?,
                position: std::num::NonZeroU32::new(position).unwrap(),
            }
        }
        C::Remove => SheetEdit::Remove { sheet: require()? },
        C::SetVisibility(visibility) => SheetEdit::SetVisibility {
            sheet: require()?,
            visibility,
        },
        C::SetTabColor(color) => {
            let sheet = require()?;
            if model.definitions().tab_color(sheet) == color.as_ref() {
                return Ok(Vec::new());
            }
            return Ok(vec![CellEdit::TabColor { sheet, color }]);
        }
        C::Hide | C::Show => {
            let sheet = require()?;
            if model.sheet_by_id(sheet).unwrap().visibility() == SheetVisibility::VeryHidden {
                return Err("This sheet is VeryHidden; unhiding it is unavailable here".to_owned());
            }
            SheetEdit::SetVisibility {
                sheet,
                visibility: if change == C::Hide {
                    SheetVisibility::Hidden
                } else {
                    SheetVisibility::Visible
                },
            }
        }
    };
    Ok(vec![CellEdit::Sheet(edit)])
}

pub use calc_value::stored_axis_size;

pub(crate) fn axis_format_edits(
    host: &HostState,
    sheet: SheetId,
    rows: bool,
    first: u32,
    count: u32,
    size_bits: Option<u64>,
    hidden: Option<bool>,
) -> Result<Vec<CellEdit>, String> {
    if rows
        && first == 1
        && count == Axis::Rows.size()
        && hidden.is_none()
        && let Some(size) = size_bits
    {
        return whole_sheet_row_height(host, sheet, f64::from_bits(size));
    }
    if let (true, None, Some(hidden)) = (rows, size_bits, hidden) {
        return prepare_axis_visibility(host, sheet, rows, &[(first, first.saturating_add(count).saturating_sub(1))], hidden);
    }
    let formats = axis_formats(host, sheet, rows, first, count, size_bits, hidden)?;
    Ok(axis_edits_with_drawings(host, sheet, formats))
}

fn whole_sheet_row_height(
    host: &HostState,
    sheet: SheetId,
    points: f64,
) -> Result<Vec<CellEdit>, String> {
    check_dimension_sheet(host, sheet, true)?;
    check_row_visibility(host, sheet, 1, Axis::Rows.size(), true)?;
    let height = stored_axis_size(true, points)?
        .and_then(calc_doc_model::FiniteNumber::new)
        .ok_or("Hiding every row with a zero height is not modelled (dc-xki2a)")?;
    let layouts = host.model().definitions().axis_layouts();
    let mut edits = Vec::new();
    if layouts.default_row_height(sheet) != Some(height) {
        edits.push(CellEdit::DefaultRowHeight {
            sheet,
            height: Some(height),
        });
    }
    for (row, old) in layouts.bands(sheet, Axis::Rows) {
        let next = old
            .with_size(Some(height.get()), false)
            .expect("validated height")
            .with_hidden(false);
        if next != old {
            edits.push(CellEdit::AxisFormat(
                crate::AxisFormatEdit::new(sheet, Axis::Rows, row, next).expect("stored row"),
            ));
        }
    }
    edits.extend(crate::shapes::kept_sizes(host, sheet, &edits));
    Ok(edits)
}

/// Give a worksheet's columns that have no width of their own this width, in characters of the default font.
pub fn prepare_default_column_width(host: &HostState, sheet: SheetId, characters: f64) -> Result<Vec<CellEdit>, String> {
    check_dimension_sheet(host, sheet, false)?;
    let width = calc_value::stored_axis_size_with_digit_width(false, characters, host.default_digit_px() as u32)?
        .and_then(calc_doc_model::FiniteNumber::new)
        .ok_or("Standard width must be more than 0.")?;
    if host.default_column_width(sheet) == Some(width.get()) {
        return Ok(Vec::new());
    }
    let mut edits = vec![CellEdit::DefaultColumnWidth { sheet, width: Some(width) }];
    edits.extend(crate::shapes::kept_sizes(host, sheet, &edits));
    Ok(edits)
}

/// Prepare column visibility for inclusive ranges, preserving drawings against the final widths.
pub fn prepare_column_visibility(
    host: &HostState,
    sheet: SheetId,
    bands: &[(u32, u32)],
    hidden: bool,
) -> Result<Vec<CellEdit>, String> {
    prepare_axis_visibility(host, sheet, false, bands, hidden)
}

/// Prepare row visibility for inclusive ranges, preserving drawings against the final heights.
pub fn prepare_row_visibility(
    host: &HostState,
    sheet: SheetId,
    bands: &[(u32, u32)],
    hidden: bool,
) -> Result<Vec<CellEdit>, String> {
    prepare_axis_visibility(host, sheet, true, bands, hidden)
}

/// Prepare one height or width for inclusive ranges of rows or columns, preserving drawings
/// against the final sizes. A size of 0 hides them.
pub fn prepare_axis_sizes(
    host: &HostState,
    sheet: SheetId,
    rows: bool,
    bands: &[(u32, u32)],
    size: f64,
) -> Result<Vec<CellEdit>, String> {
    let mut formats = BTreeMap::new();
    for &(first, last) in bands {
        let count = last
            .checked_sub(first)
            .and_then(|span| span.checked_add(1))
            .ok_or(if rows {
                "Invalid row range"
            } else {
                "Invalid column range"
            })?;
        for edit in axis_formats(host, sheet, rows, first, count, Some(size.to_bits()), None)? {
            formats.insert(edit.index(), edit);
        }
    }
    Ok(axis_edits_with_drawings(host, sheet, formats.into_values()))
}

fn prepare_axis_visibility(
    host: &HostState,
    sheet: SheetId,
    rows: bool,
    bands: &[(u32, u32)],
    hidden: bool,
) -> Result<Vec<CellEdit>, String> {
    let mut formats = BTreeMap::new();
    let mut edits = Vec::new();
    let to_the_end = |band: &&(u32, u32)| rows && band.1 == crate::value::MAX_ROWS && band.1 - band.0.min(band.1) >= 16_384;
    if let Some(&(first, _)) = bands.iter().find(to_the_end) {
        edits.extend(rows_to_the_end(host, sheet, first, hidden, &mut formats)?);
    }
    for &(first, last) in bands.iter().filter(|band| !to_the_end(band)) {
        let count = last
            .checked_sub(first)
            .and_then(|span| span.checked_add(1))
            .ok_or(if rows {
                "Invalid row range"
            } else {
                "Invalid column range"
            })?;
        for edit in axis_formats(host, sheet, rows, first, count, None, Some(hidden))? {
            formats.insert(edit.index(), edit);
        }
    }
    if rows {
        let (filters, taken) = crate::filter::hidden_under_filters(host, sheet, bands, hidden);
        // Shown is shown, however it was hidden.
        formats.retain(|row, _| !hidden || !taken.contains(row));
        edits.extend(filters);
    }
    edits.extend(formats.into_values().map(CellEdit::AxisFormat));
    edits.extend(crate::shapes::kept_sizes(host, sheet, &edits));
    Ok(edits)
}

/// How many rows one command may size, hide or group: each is an entry of its own in the file.
pub(crate) const MOST_BANDS: u32 = 262_144;

pub(crate) fn too_many_bands() -> String {
    format!("Change at most {MOST_BANDS} rows at once")
}

/// Hides or shows the rows from `first` to the end of the sheet, as Excel does: the rows without an entry of their
/// own are hidden by default, and those that differ are listed (`formats`). The edit that says so, when it changes.
fn rows_to_the_end(
    host: &HostState,
    sheet: SheetId,
    first: u32,
    hidden: bool,
    formats: &mut BTreeMap<u32, crate::AxisFormatEdit>,
) -> Result<Option<CellEdit>, String> {
    check_dimension_sheet(host, sheet, true)?;
    if first == 0 {
        return Err("The dimensions are outside the worksheet".into());
    }
    check_row_visibility(host, sheet, first, crate::value::MAX_ROWS, true)?;
    let definitions = host.model().definitions();
    let layouts = definitions.axis_layouts();
    let was = layouts.rows_hidden_by_default(sheet);
    let mut list = |row: u32, format: crate::AxisFormat| {
        formats.extend(crate::AxisFormatEdit::new(sheet, crate::Axis::Rows, row, format).map(|edit| (row, edit)));
    };
    if was != hidden {
        // The rows before keep what they show.
        let before: Vec<_> = (1..first).filter(|row| !layouts.lists_row(sheet, *row)).take(MOST_BANDS as usize + 1).collect();
        if before.len() > MOST_BANDS as usize {
            return Err(too_many_bands());
        }
        for row in before {
            list(row, layouts.get(sheet, crate::Axis::Rows, row));
        }
        for page in host.model().pages(sheet).into_iter().flatten().filter(|_| hidden) {
            for (row, ..) in page.iter().filter(|(row, ..)| *row >= first) {
                list(row, layouts.get(sheet, crate::Axis::Rows, row).with_hidden(true));
            }
        }
    }
    for (row, format) in layouts.bands(sheet, crate::Axis::Rows).filter(|(row, _)| *row >= first) {
        if format.hidden() != hidden || format.size() == Some(0.0) {
            let format = match format.size() {
                Some(0.0) if !hidden => format.with_size(None, false).expect("default size"),
                _ => format,
            };
            list(row, format.with_hidden(hidden));
        }
    }
    Ok((was != hidden).then_some(CellEdit::RowsHiddenByDefault { sheet, hidden }))
}

fn axis_edits_with_drawings(
    host: &HostState,
    sheet: SheetId,
    formats: impl IntoIterator<Item = crate::AxisFormatEdit>,
) -> Vec<CellEdit> {
    let mut edits: Vec<_> = formats.into_iter().map(CellEdit::AxisFormat).collect();
    edits.extend(crate::shapes::kept_sizes(host, sheet, &edits));
    edits
}

fn axis_formats(
    host: &HostState,
    sheet: SheetId,
    rows: bool,
    first: u32,
    count: u32,
    size_bits: Option<u64>,
    hidden: Option<bool>,
) -> Result<Vec<crate::AxisFormatEdit>, String> {
    check_dimension_sheet(host, sheet, rows)?;
    let axis = if rows {
        crate::Axis::Rows
    } else {
        crate::Axis::Columns
    };
    let last = first
        .checked_add(count)
        .and_then(|n| n.checked_sub(1))
        .filter(|n| first >= 1 && count > 0 && *n <= axis.size())
        .ok_or("The dimensions are outside the worksheet")?;
    if count > MOST_BANDS {
        return Err(too_many_bands());
    }
    if rows {
        check_row_visibility(
            host,
            sheet,
            first,
            last,
            hidden.is_some() || size_bits.is_some(),
        )?;
    }
    let size = size_bits
        .map(|b| {
            calc_value::stored_axis_size_with_digit_width(
                rows,
                f64::from_bits(b),
                host.default_digit_px() as u32,
            )
        })
        .transpose()
        .map_err(str::to_owned)?;
    let mut edits = Vec::new();
    for index in first..=last {
        let old = host
            .model()
            .definitions()
            .axis_layouts()
            .get(sheet, axis, index);
        let mut new = old;
        if let Some(size) = size {
            new = match size {
                None => old.with_hidden(true),
                Some(n) => old
                    .with_size(Some(n), !rows)
                    .expect("a checked size")
                    .with_hidden(false),
            };
        }
        if let Some(hidden) = hidden {
            new = if !hidden && new.size() == Some(0.0) {
                new.with_size(None, false)
                    .expect("default size")
                    .with_hidden(false)
            } else {
                new.with_hidden(hidden)
            };
        }
        if old != new {
            edits.push(
                crate::AxisFormatEdit::new(sheet, axis, index, new).expect("checked band indices"),
            );
        }
    }
    Ok(edits)
}

fn check_dimension_sheet(host: &HostState, sheet: SheetId, rows: bool) -> Result<(), String> {
    if host.model().sheet_by_id(sheet).is_none() {
        return Err("The sheet is unavailable".into());
    }
    if host.loaded().sheet(sheet).is_some_and(|s| s.geometry().outline_unsupported) {
        return Err("Imported outline metadata is not modelled for dimension edits (dc-971p); nothing changed".into());
    }
    let edit = match host.editor() {
        // The object model asked already.
        crate::Editor::Program => crate::ProtectedEdit::Checked,
        crate::Editor::Person if rows => crate::ProtectedEdit::Rows,
        crate::Editor::Person => crate::ProtectedEdit::Columns,
    };
    if host.protection_refuses(sheet, edit).unwrap_or(true) {
        return Err("Dimensions on a protected sheet are not available here".into());
    }
    Ok(())
}

fn check_row_visibility(
    host: &HostState,
    sheet: SheetId,
    first: u32,
    last: u32,
    changes_visibility: bool,
) -> Result<(), String> {
    let definitions = host.model().definitions();
    let filter = definitions.auto_filter(sheet);
    if changes_visibility && filter.is_some_and(|f| {
        f.unsupported && first <= f.area.last().row() && last > f.area.first().row()
    }) {
        return Err("Row visibility for imported filter metadata is not modelled (dc-971p); nothing changed".into());
    }
    if definitions.hidden_rows(sheet, first, last).any(|(row, why)| {
        why == crate::RowHidden::Filtered
            && !filter.is_some_and(|f| f.filtered_rows.contains(&row))
            && !definitions.tables().iter().any(|t| {
                t.sheet == sheet && t.filter.as_ref().is_some_and(|f| !f.unsupported && f.filtered_rows.contains(&row))
            })
    }) {
        return Err("Rows hidden by an imported table filter cannot be resized or shown here (dc-971p)".into());
    }
    Ok(())
}

/// Gives a cell's format the parts of its style, which was `before` and is `after`, that are not the cell's own.
fn follow_style(cell: &mut calc_doc_model::CellFormat, before: &calc_doc_model::CellFormat, after: &calc_doc_model::CellFormat) {
    // A style that has no part of its own to say takes it from nowhere: 0 is what cells without one show.
    let same = |cell: Option<u32>, style: Option<u32>| cell.unwrap_or(0) == style.unwrap_or(0);
    if after.apply_number_format && !cell.apply_number_format && (!before.apply_number_format || same(cell.number_format_id, before.number_format_id)) {
        cell.number_format_id = after.number_format_id;
    }
    if after.apply_font && !cell.apply_font && (!before.apply_font || same(cell.font_id, before.font_id)) {
        cell.font_id = after.font_id;
    }
    if after.apply_fill && !cell.apply_fill && (!before.apply_fill || same(cell.fill_id, before.fill_id)) {
        cell.fill_id = after.fill_id;
    }
    if after.apply_border && !cell.apply_border && (!before.apply_border || same(cell.border_id, before.border_id)) {
        cell.border_id = after.border_id;
    }
    if after.apply_alignment && !cell.apply_alignment && (!before.apply_alignment || cell.alignment == before.alignment) {
        cell.alignment.clone_from(&after.alignment);
    }
    if after.apply_protection && !cell.apply_protection && (!before.apply_protection || cell.protection == before.protection) {
        cell.protection.clone_from(&after.protection);
    }
}

/// Changes the format of a named style, and with it the cells that have the style: each part of a cell's format that is
/// not its own follows (dc-lj4j5). A part that the style leaves out stays left out, and its cells stay as they are, until
/// the style takes it up (Excel 16.0.20729).
fn change_style(
    styles: &mut calc_doc_model::StyleTable,
    index: u32,
    change: impl FnOnce(&mut calc_doc_model::StyleTable, &mut calc_doc_model::CellFormat) -> Result<(), String>,
) -> Result<(), String> {
    let xf_id = styles.cell_styles.get(index as usize).ok_or("The style is unavailable")?.xf_id;
    let before = styles.cell_style_formats.get(xf_id as usize).ok_or("The style's format is missing")?.clone();
    let mut after = before.clone();
    change(styles, &mut after)?;
    if after == before {
        return Ok(());
    }
    for cell in styles.cell_formats.iter_mut().filter(|cell| cell.xf_id.unwrap_or(0) == xf_id) {
        follow_style(cell, &before, &after);
    }
    if let Some(style) = styles.cell_styles.get_mut(index as usize).filter(|style| style.builtin_id.is_some()) {
        style.custom_builtin = true;
    }
    styles.cell_style_formats[xf_id as usize] = after;
    Ok(())
}

fn style_table_edits(host: &HostState, change: StyleChange) -> Result<Vec<CellEdit>, String> {
    let mut styles = (**host.styles()).clone();
    match change {
        StyleChange::Theme(theme) => {
            // The fonts that follow the theme get its new typefaces, and so do the cells and styles that have them.
            let before = host.theme_looks();
            for (at, scheme) in ["major", "minor"].iter().enumerate() {
                if before.fonts[at] == theme.fonts[at] {
                    continue;
                }
                for id in 0..styles.fonts.len() {
                    if styles.fonts[id].scheme.as_deref() != Some(scheme) {
                        continue;
                    }
                    let new = styles.fonts.len() as u32;
                    let font = calc_doc_model::Font { name: Some(theme.fonts[at].clone()), ..styles.fonts[id].clone() };
                    styles.fonts.push(font);
                    styles.sources.fonts.insert(new, id as u32);
                    let id = Some(id as u32);
                    for format in styles.cell_formats.iter_mut().chain(&mut styles.cell_style_formats).filter(|format| format.font_id == id) {
                        format.font_id = Some(new);
                    }
                }
            }
            styles.theme = Some(theme);
        }
        StyleChange::Palette(colors) => {
            // The file has the eight basic colors before the 56 of the palette.
            styles.colors.indexed = colors.map_or_else(Vec::new, |colors| {
                let basic = (0..8).map(|index| host.indexed_color(index).unwrap_or_default());
                basic.chain(colors).map(|rgb| calc_doc_model::StyleColor {
                    rgb: Some(format!("FF{}", rgb.trim_start_matches('#').to_ascii_uppercase())),
                    ..Default::default()
                }).collect()
            });
        }
        StyleChange::Add { name, based_on, parts } => {
            if name.encode_utf16().count() > 255 {
                return Err("Use a style name of at most 255 characters".into());
            }
            if styles
                .cell_styles
                .iter()
                .any(|s| s.is_named(&name))
                || calc_doc::cell_styles::unused_cell_styles(&styles).any(|unused| unused.eq_ignore_ascii_case(&name))
            {
                return Err("A style with this name already exists".into());
            }
            let normal = styles
                .cell_styles
                .iter()
                .find(|s| s.name == "Normal")
                .map(|s| s.xf_id)
                .ok_or("The workbook has no Normal style to copy")?;
            let mut base = match based_on {
                Some(cell_xf_index) => {
                    let cell_xf = styles
                        .cell_formats
                        .get(cell_xf_index as usize)
                        .ok_or("The source cell format is unavailable")?;
                    let parent = cell_xf
                        .xf_id
                        .and_then(|id| styles.cell_style_formats.get(id as usize))
                        .or_else(|| styles.cell_style_formats.get(normal as usize))
                        .cloned()
                        .unwrap_or_default();
                    calc_doc_model::CellFormat {
                        number_format_id: cell_xf.number_format_id.or(parent.number_format_id),
                        font_id: cell_xf.font_id.or(parent.font_id),
                        fill_id: cell_xf.fill_id.or(parent.fill_id),
                        border_id: cell_xf.border_id.or(parent.border_id),
                        xf_id: None,
                        quote_prefix: false,
                        pivot_button: false,
                        checkbox: false,
                        apply_number_format: cell_xf.apply_number_format
                            || parent.apply_number_format,
                        apply_font: cell_xf.apply_font || parent.apply_font,
                        apply_fill: cell_xf.apply_fill || parent.apply_fill,
                        apply_border: cell_xf.apply_border || parent.apply_border,
                        apply_alignment: cell_xf.apply_alignment || parent.apply_alignment,
                        apply_protection: cell_xf.apply_protection || parent.apply_protection,
                        alignment: cell_xf.alignment.clone().or(parent.alignment),
                        protection: cell_xf.protection.clone().or(parent.protection),
                    }
                }
                None => styles
                    .cell_style_formats
                    .get(normal as usize)
                    .ok_or("The Normal style's format is missing")?
                    .clone(),
            };
            if let Some(parts) = parts {
                base.apply_number_format = parts.number;
                base.apply_alignment = parts.alignment;
                base.apply_font = parts.font;
                base.apply_border = parts.border;
                base.apply_fill = parts.fill;
                base.apply_protection = parts.protection;
            }
            let xf_id = styles.cell_style_formats.len() as u32;
            styles.cell_style_formats.push(base);
            styles.cell_styles.push(calc_doc_model::CellStyle {
                name,
                local_name: None,
                xf_id,
                builtin_id: None,
                custom_builtin: false,
                hidden: false,
            });
        }
        StyleChange::Remove { index } => {
            let index = index as usize;
            let style = styles.cell_styles.get(index).ok_or("The style is unavailable")?.clone();
            let normal = styles.cell_styles.iter().find(|s| s.name == "Normal").map_or(0, |s| s.xf_id);
            let held = |id: u32| styles.cell_style_formats.get(id as usize).cloned().unwrap_or_default();
            let (before, after) = (held(style.xf_id), held(normal));
            // The cells of a deleted style get the style Normal and keep what is their own (ww21; Excel 16.0.20729).
            for cell in styles.cell_formats.iter_mut().filter(|cell| cell.xf_id == Some(style.xf_id)) {
                cell.xf_id = Some(normal);
                follow_style(cell, &before, &after);
            }
            styles.removed_styles.extend(style.builtin_id);
            styles.cell_styles.remove(index);
        }
        StyleChange::Flag { index, member, value } => change_style(&mut styles, index, |_, base| {
            match member.as_str() {
                "WrapText" => base.alignment.get_or_insert_with(Default::default).wrap_text = value,
                "AddIndent" => base.alignment.get_or_insert_with(Default::default).justify_last_line = value,
                "ShrinkToFit" => base.alignment.get_or_insert_with(Default::default).shrink_to_fit = value,
                "Locked" => base.protection.get_or_insert_with(Default::default).locked = Some(value),
                _ => base.protection.get_or_insert_with(Default::default).hidden = Some(value),
            }
            Ok(())
        })?,
        StyleChange::ReadingOrder { index, order } => change_style(&mut styles, index, |_, base| {
            base.alignment.get_or_insert_with(Default::default).reading_order = Some(order).filter(|order| *order != 0);
            Ok(())
        })?,
        StyleChange::Alignment { index, horizontal, vertical, indent, rotation } => change_style(&mut styles, index, |_, base| {
            let a = base.alignment.get_or_insert_with(Default::default);
            if horizontal.is_some() {
                a.horizontal = horizontal;
            }
            if vertical.is_some() {
                a.vertical = vertical;
            }
            if let Some(i) = indent {
                a.indent = Some(i.to_string());
            }
            if let Some(r) = rotation {
                a.text_rotation = Some(if r < 0 { 90 - r } else { r }.to_string());
            }
            Ok(())
        })?,
        StyleChange::Font { index, patch } => {
            patch.validate()?;
            change_style(&mut styles, index, |styles, base| {
                let source = base.font_id.unwrap_or(0);
                let before = styles.fonts.get(source as usize).ok_or("The source font is unavailable")?;
                let font = crate::format::apply_font_patch(before, &patch)?;
                if &font != before {
                    let id = u32::try_from(styles.fonts.len()).map_err(|_| "Too many fonts")?;
                    styles.fonts.push(font);
                    styles.sources.fonts.insert(id, source);
                    base.font_id = Some(id);
                }
                Ok(())
            })?;
        }
        StyleChange::Interior { index, patch } => change_style(&mut styles, index, |styles, base| {
            let source = base.fill_id.unwrap_or(0);
            let before = styles.fills.get(source as usize).ok_or("The source fill is unavailable")?;
            let fill = crate::format::interior_fill(before, &patch)?;
            if &fill != before {
                let id = styles.fills.len() as u32;
                styles.fills.push(fill);
                styles.sources.fills.insert(id, source);
                base.fill_id = Some(id);
            }
            Ok(())
        })?,
        StyleChange::NumberFormat { index, code } => change_style(&mut styles, index, |styles, base| {
            base.number_format_id = Some(crate::format::number_format_id(styles, &code)?);
            Ok(())
        })?,
        StyleChange::Border { index, edges } => change_style(&mut styles, index, |styles, base| {
            let source = base.border_id.unwrap_or(0);
            let before = styles.borders.get(source as usize).ok_or("The source border is unavailable")?;
            let mut border = before.clone();
            crate::format_edges::apply(&mut border, &edges)?;
            if &border != before {
                let id = styles.borders.len() as u32;
                styles.borders.push(border);
                styles.sources.borders.insert(id, source);
                base.border_id = Some(id);
            }
            Ok(())
        })?,
        StyleChange::Part { index, member, on } => change_style(&mut styles, index, |_, base| {
            *match member.as_str() {
                "IncludeNumber" => &mut base.apply_number_format,
                "IncludeFont" => &mut base.apply_font,
                "IncludeAlignment" => &mut base.apply_alignment,
                "IncludeBorder" => &mut base.apply_border,
                "IncludePatterns" => &mut base.apply_fill,
                _ => &mut base.apply_protection,
            } = on;
            Ok(())
        })?,
    }
    Ok(vec![CellEdit::Styles(std::sync::Arc::new(styles))])
}

pub(crate) fn conditional_edits(
    host: &HostState,
    sheet: crate::value::SheetId,
    revision: u64,
    index: Option<u32>,
    change: ConditionalChange,
) -> Result<Vec<CellEdit>, String> {
    if revision != host.revision().get() {
        return Err("Rules changed; reopen the current rule and try again".into());
    }
    if !host.edited_by_a_program() && host.sheet_edit_refused(sheet) {
        return Err("Worksheet protection prevents conditional rule edits".into());
    }
    if host
        .loaded()
        .sheet(sheet)
        .is_some_and(|s| s.conditional_formats().iter().any(|b| b.unread_container))
    {
        return Err("This worksheet has additional conditional-rule metadata; editing its rules is unavailable and the file is preserved (dc-971p)".into());
    }
    let mut rules = host.model().definitions().conditional_rules(sheet).to_vec();
    let ranges = |text: &str| -> Result<Vec<GridArea>, String> {
        let at = CellKey::new(sheet, 1, 1).unwrap();
        let mut areas = Vec::new();
        for token in text.split_whitespace() {
            match host.resolve_reference_text(at, token) {
                crate::ReferenceTarget::Area(a) if a.sheet() == sheet => areas.push(a),
                _ => {
                    return Err("Applies to needs space-separated ranges on this worksheet".into());
                }
            }
        }
        if areas.is_empty() || areas.len() > 128 {
            return Err("Choose between 1 and 128 ranges".into());
        }
        Ok(areas)
    };
    let mut staged_styles = None;
    let mut replaced = None;
    let (change, first) = match change {
        ConditionalChange::First(change) => (*change, true),
        ConditionalChange::Replace(change) => {
            let held = index.and_then(|index| rules.get(index as usize)).ok_or("Select a rule first")?;
            let parsed = crate::conditional_rule(held)?;
            if parsed.has_unheld_extension() {
                return Err("Editing extension-backed rules is unavailable; the imported rule is preserved (dc-971p)".into());
            }
            replaced = Some((held.priority, held.stop, parsed.dxf, parsed.format));
            (*change, false)
        }
        change => (change, false),
    };
    let added = match &change {
        ConditionalChange::Add {
            kind,
            applies,
            color,
        } => Some(crate::new_conditional_rule(
            ranges(applies)?,
            kind,
            color.trim_start_matches('#'),
        )?),
        ConditionalChange::Visual { applies, rule } => Some(calc_doc::new_visual_rule(ranges(applies)?, rule)?),
        ConditionalChange::Condition {
            kind,
            applies,
            color,
            formulas,
            operator,
            rank,
            percent,
            stop,
            format,
        } => {
            let areas = ranges(applies)?;
            let mut dxf = (**format).clone();
            if let Some(color) = crate::format::color(color.trim())? {
                dxf.fill = Some(solid_conditional_fill(color));
            }
            if let Some(number) = &mut dxf.number_format {
                *number = differential_number_format(host.styles(), &number.code);
            }
            // A rule without formatting (what `FormatConditions.Add` makes) has its own format, never
            // shared, so a later `Format` change touches this rule only.
            let unformatted = dxf == calc_doc_model::DifferentialFormat::default();
            let mut styles = (**host.styles()).clone();
            let id = styles
                .differential_formats
                .iter()
                .position(|old| !unformatted && old == &dxf)
                .unwrap_or_else(|| {
                    let id = styles.differential_formats.len();
                    styles.differential_formats.push(dxf);
                    id
                });
            let mut converted = Vec::new();
            for formula in formulas {
                let text = crate::FormulaText::new(crate::value::ExcelText::from_utf16_code_units(
                    formula
                        .trim()
                        .trim_start_matches('=')
                        .encode_utf16()
                        .collect(),
                ))
                .map_err(|e| e.to_string())?;
                let form = crate::file_form_on_sheet(
                    &text,
                    host.model(),
                    sheet,
                )
                .map_err(|e| format!("Conditional formula is unavailable: {e:?}"))?;
                converted.push(
                    String::from_utf16_lossy(&form.text)
                        .trim_start_matches('=')
                        .to_owned(),
                );
            }
            let mut source = calc_doc::new_condition_rule(
                areas, kind, operator, converted, *rank, *percent, id as u32,
            )?;
            source.stop = *stop;
            staged_styles = Some(styles);
            Some(source)
        }
        _ => None,
    };
    if let Some((mut source, (priority, stop, dxf, format))) = added.clone().zip(replaced) {
        if let ConditionalChange::Condition { .. } = &change {
            if let Some(dxf) = dxf {
                source = calc_doc::conditional_with_dxf(&source, dxf)?;
                staged_styles = None;
            } else if let Some(format) = format {
                let mut styles = (**host.styles()).clone();
                source = calc_doc::conditional_with_dxf(&source, styles.differential_formats.len() as u32)?;
                styles.differential_formats.push(*format);
                staged_styles = Some(styles);
            }
        }
        let held = &mut rules[index.expect("a rule was found there") as usize];
        (source.priority, source.stop, source.authored, source.serial) = (priority, stop, true, held.serial);
        *held = source;
    } else if let Some(mut source) = added {
        source.priority = rules
            .iter()
            .map(|r| r.priority)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        if first {
            source.priority = 0;
            rules.iter_mut().for_each(|rule| rule.authored = true);
        }
        rules.push(source);
    } else if let ConditionalChange::Arrange { order } = change {
        let mut ranks = vec![None; rules.len()];
        for (rank, index) in order.into_iter().enumerate() {
            let slot = ranks
                .get_mut(index as usize)
                .ok_or("Select a current rule")?;
            if slot.replace(rank as i64 + 1).is_some() {
                return Err("A conditional rule can only appear once".into());
            }
        }
        let mut retained = Vec::new();
        for (mut rule, rank) in rules.into_iter().zip(ranks) {
            if let Some(rank) = rank {
                rule.authored |= rule.priority != rank;
                rule.priority = rank;
                retained.push(rule);
            } else if crate::conditional_rule(&rule)?.has_unheld_extension() {
                return Err("Removing extension-backed rules is unavailable; the imported rule is preserved (dc-971p)".into());
            }
        }
        rules = retained;
    } else {
        let i = index
            .map(|i| i as usize)
            .filter(|i| *i < rules.len())
            .ok_or("Select a rule first")?;
        let parsed = crate::conditional_rule(&rules[i])?;
        match change {
            ConditionalChange::Update {
                applies,
                formulas,
                stop,
                format,
            } => {
                let areas = ranges(&applies)?;
                if parsed.has_unheld_extension() {
                    return Err("Editing extension-backed rules is unavailable; the imported rule is preserved (dc-971p)".into());
                }
                let mut formulas = formulas;
                if formulas != rules[i].formulas {
                    if !matches!(parsed.kind.as_str(), "cellIs" | "expression")
                        || formulas.len() != rules[i].formulas.len()
                    {
                        return Err("This rule condition cannot be edited yet (dc-971p)".into());
                    }
                    for formula in &mut formulas {
                        let text = crate::FormulaText::new(
                            crate::value::ExcelText::from_utf16_code_units(
                                formula
                                    .trim()
                                    .trim_start_matches('=')
                                    .encode_utf16()
                                    .collect(),
                            ),
                        )
                        .map_err(|e| e.to_string())?;
                        let form = crate::file_form_on_sheet(
                            &text,
                            host.model(),
                            sheet,
                        )
                        .map_err(|e| format!("Conditional formula is unavailable: {e:?}"))?;
                        *formula = String::from_utf16_lossy(&form.text)
                            .trim_start_matches('=')
                            .to_owned();
                    }
                }
                rules[i].areas = areas;
                rules[i].formulas = formulas;
                rules[i].stop =
                    stop && !matches!(parsed.kind.as_str(), "colorScale" | "dataBar" | "iconSet");
                rules[i].authored = true;
                if let Some(mut format) = format {
                    if let Some(number) = &mut format.number_format {
                        *number = differential_number_format(host.styles(), &number.code);
                    }
                    staged_styles = Some(set_rule_format(host, sheet, &mut rules, i, parsed.dxf, *format)?);
                }
            }
            ConditionalChange::Format { dxf } => {
                staged_styles = Some(set_rule_format(host, sheet, &mut rules, i, parsed.dxf, *dxf)?);
            }
            ConditionalChange::Remove => {
                if parsed.has_unheld_extension() {
                    return Err("Removing extension-backed rules is unavailable; the imported rule is preserved (dc-971p)".into());
                }
                rules.remove(i);
            }
            ConditionalChange::Priority { rank } => {
                let mut order = (0..rules.len()).collect::<Vec<_>>();
                order.sort_by_key(|&n| rules[n].priority);
                let old = order.iter().position(|&n| n == i).unwrap();
                let to = (rank as usize)
                    .checked_sub(1)
                    .filter(|t| *t < order.len())
                    .ok_or("Priority is out of range")?;
                let moved = order.remove(old);
                order.insert(to, moved);
                for (rank, index) in order.into_iter().enumerate() {
                    rules[index].priority = rank as i64 + 1;
                    rules[index].authored = true;
                }
            }
            ConditionalChange::Move { up } => {
                let mut order = (0..rules.len()).collect::<Vec<_>>();
                order.sort_by_key(|&n| rules[n].priority);
                let old = order.iter().position(|&n| n == i).unwrap();
                let destination = if up {
                    old.saturating_sub(1)
                } else {
                    (old + 1).min(order.len() - 1)
                };
                order.swap(old, destination);
                for (rank, index) in order.into_iter().enumerate() {
                    rules[index].priority = rank as i64 + 1;
                    rules[index].authored = true;
                }
            }
            _ => unreachable!(),
        }
    }
    let mut order = (0..rules.len()).collect::<Vec<_>>();
    order.sort_by_key(|&n| rules[n].priority);
    for (rank, index) in order.into_iter().enumerate() {
        rules[index].priority = rank as i64 + 1;
    }
    let mut edits = vec![CellEdit::ConditionalRules { sheet, rules }];
    if let Some(styles) = staged_styles
        && &styles != host.styles().as_ref()
    {
        edits.insert(0, CellEdit::Styles(std::sync::Arc::new(styles)));
    }
    Ok(edits)
}

/// A bounded row permutation. Ordering comes from the existing evaluator; edits use the same
/// immutable copy snapshots and reference relocation as Paste, in one transaction. Source-only
/// metadata and unsupported qualified references remain refused. Notes and validations follow
/// the same validated permutation without overwriting one row’s metadata with another’s.
/// Prepares the worksheet's row permutation and its authored metadata as one edit.
pub fn prepare_sort_rows(
    host: &HostState,
    area: GridArea,
    keys: &[SortKey],
    header: bool,
    revision: u64,
    options: &SortOptions,
) -> Result<Vec<CellEdit>, String> {
    prepare_sort_rows_moving(host, area, keys, header, revision, options).map(|(edits, _)| edits)
}

/// [`prepare_sort_rows`], and where the formulas of its edits come from.
pub fn prepare_sort_rows_from(
    host: &HostState,
    area: GridArea,
    keys: &[SortKey],
    header: bool,
    revision: u64,
    options: &SortOptions,
) -> Result<(Vec<CellEdit>, crate::ShownFrom), String> {
    prepare_sort_rows_moving(host, area, keys, header, revision, options).map(|(edits, rows)| (edits, crate::ShownFrom::moved(area, rows)))
}

/// Put the rows that show the same fill, font color or icon as `at` above the others. A single selected cell stands
/// for its table's rows, its filter's or its current region; returns the edits, where their formulas come from and the
/// sorted range.
pub fn prepare_sort_on_top(
    host: &HostState,
    selected: GridArea,
    at: CellKey,
    kind: MarkKind,
    revision: u64,
) -> Result<(Vec<CellEdit>, crate::ShownFrom, GridArea), String> {
    let definitions = host.model().definitions();
    let (area, header) = if selected.cell_count() > 1 {
        (selected, false)
    } else if let Some(table) = definitions
        .tables()
        .iter()
        .find(|table| table.area.contains(at))
    {
        let (from, to) = (table.area.first(), table.area.last());
        let body = |row: Option<u32>, column| {
            row.and_then(|row| CellKey::new(at.sheet(), row, column).ok())
        };
        let body = body(from.row().checked_add(table.header_rows), from.column())
            .zip(body(to.row().checked_sub(table.totals_rows), to.column()))
            .and_then(|(from, to)| GridArea::new(from, to).ok())
            .ok_or("The table has no data rows")?;
        (body, false)
    } else if let Some(list) = definitions
        .auto_filter(at.sheet())
        .map(|filter| if filter.area.contains(at) { filter.area } else { crate::filter::with_rows_below(host, filter.area) })
        .filter(|list| list.contains(at))
    {
        // The arrow offers the colors of the rows right below the filter too, and they come in as with a condition.
        (list, true)
    } else {
        let region = crate::filter::current_region(host, at);
        (region, has_header(host, region))
    };
    let first = area.first().row() + u32::from(header);
    if !area.contains(at) || at.row() < first {
        return Err("Select a cell in the data rows to sort.".into());
    }
    let keys = [SortKey {
        column: at.column(),
        descending: false,
    }];
    let options = SortOptions::default();
    let (edits, rows) = sort_rows(
        host,
        area,
        &keys,
        header,
        revision,
        &options,
        RowOrder::MarkFirst(at, kind),
    )?;
    Ok((edits, crate::ShownFrom::moved(area, rows), area))
}

/// Whether the first row of a region looks like its header: only text, over a column that holds something else or
/// in bold over a row that is not (Excel 16.0.20625, dc-q4i5y). A plain row of text over text is sorted along.
pub(crate) fn has_header(host: &HostState, region: GridArea) -> bool {
    let input = |row, column| {
        CellKey::new(region.sheet(), row, column)
            .ok()
            .and_then(|at| host.model().cell(at))
    };
    let bold = |row, column| {
        CellKey::new(region.sheet(), row, column).is_ok_and(|at| crate::filter::is_bold(host, at))
    };
    let first = region.first().row();
    let columns = || region.first().column()..=region.last().column();
    region.row_count() > 1
        && columns().all(|column| matches!(input(first, column), Some(crate::CellInput::Text(_))))
        && columns().any(|column| {
            input(first + 1, column)
                .is_some_and(|below| !matches!(below, crate::CellInput::Text(_)))
                || bold(first, column) && !bold(first + 1, column)
        })
}

/// Put the data rows of `area` in the order of `rows`, their present row numbers: a sort without keys. With the source row of
/// each target row, as [`prepare_sort_rows_moving`] gives them.
pub(crate) fn prepare_row_order(host: &HostState, area: GridArea, header: bool, rows: &[u32]) -> Result<(Vec<CellEdit>, BTreeMap<u32, u32>), String> {
    let keys = [SortKey { column: area.first().column(), descending: false }];
    let order = RowOrder::Given(rows);
    sort_rows(host, area, &keys, header, host.revision().get(), &SortOptions::default(), order)
}

/// [`prepare_sort_rows`], with the rows the sort moves: the source row of each target row. Under Manual
/// calculation Excel moves a sorted cell's shown value with its formula (dc-brv78).
pub(crate) fn prepare_sort_rows_moving(
    host: &HostState,
    area: GridArea,
    keys: &[SortKey],
    header: bool,
    revision: u64,
    options: &SortOptions,
) -> Result<(Vec<CellEdit>, BTreeMap<u32, u32>), String> {
    sort_rows(host, area, keys, header, revision, options, RowOrder::Values)
}

/// What puts the rows of a sort in their order.
#[derive(Clone, Copy)]
enum RowOrder<'a> {
    /// The keys' values.
    Values,
    /// The rows that look like this cell come first.
    MarkFirst(CellKey, MarkKind),
    /// These rows, in this order.
    Given(&'a [u32]),
    /// The keys' values, once the filter of the table with this part, or without one the worksheet's own, hides these rows
    /// in place of its present ones.
    Refiltered(Option<&'a str>, &'a BTreeSet<u32>),
}

/// Whether the filter of the table with this part, or without one the worksheet's own, has a condition.
fn filter_decides(host: &HostState, sheet: SheetId, part: Option<&str>) -> bool {
    let definitions = host.model().definitions();
    let filter = match part {
        Some(part) => definitions.tables().iter().find(|table| table.part == part).and_then(|table| table.filter.as_ref()),
        None => definitions.auto_filter(sheet),
    };
    filter.is_some_and(|filter| !filter.columns.is_empty())
}

/// Sort the rows of `table` that `filtered` leaves visible once more as they were sorted last: the second half of
/// Reapply. None when nothing remembers a sort.
pub(crate) fn prepare_sort_again(
    host: &HostState,
    table: &calc_doc_model::Table,
    filtered: &BTreeSet<u32>,
) -> Result<Option<(Vec<CellEdit>, crate::ShownFrom)>, String> {
    let (from, to) = (table.area.first(), table.area.last());
    let rows = (from.row() + table.header_rows, to.row() - table.totals_rows);
    sort_body_again(host, table.area, rows, &table.sorted, from.column(), RowOrder::Refiltered(Some(&table.part), filtered))
}

/// [`prepare_sort_again`] for the worksheet's own filter, as Reapply leaves it.
pub(crate) fn prepare_list_sort_again(
    host: &HostState,
    filter: &calc_doc_model::AutoFilter,
) -> Result<Option<(Vec<CellEdit>, crate::ShownFrom)>, String> {
    let rows = (filter.area.first().row() + 1, filter.area.last().row());
    sort_body_again(host, filter.area, rows, &filter.sorted, 0, RowOrder::Refiltered(None, &filter.filtered_rows))
}

/// Sort the `rows` of `area` by `sorted`, whose columns count from `left`.
fn sort_body_again(
    host: &HostState,
    area: GridArea,
    rows: (u32, u32),
    sorted: &[SortedKey],
    left: u32,
    order: RowOrder<'_>,
) -> Result<Option<(Vec<CellEdit>, crate::ShownFrom)>, String> {
    if sorted.is_empty() || rows.0 >= rows.1 {
        return Ok(None);
    }
    let keys: Vec<SortKey> = sorted.iter().map(|key| SortKey { column: left + key.column, descending: key.descending }).collect();
    let options = SortOptions {
        case_sensitive: sorted.iter().any(|key| key.case_sensitive),
        custom_orders: sorted.iter().map(|key| key.list.clone()).collect(),
        marks: sorted.iter().map(|key| key.look.as_ref().map(|look| crate::filter::mark_of(host, look)).transpose()).collect::<Result<_, _>>()?,
        texts_as_numbers: sorted.iter().map(|key| key.texts_as_numbers).collect(),
        unremembered: false,
    };
    let corner = |row, column| CellKey::new(area.sheet(), row, column).map_err(|e| e.to_string());
    let body = GridArea::new(corner(rows.0, area.first().column())?, corner(rows.1, area.last().column())?).map_err(|e| e.to_string())?;
    sort_rows(host, body, &keys, false, host.revision().get(), &options, order)
        .map(|(edits, rows)| Some((edits, crate::ShownFrom::moved(body, rows))))
}

/// The rows that Range.Sort on `area` orders where a table has part in it, and whether the first of them is the table's
/// header: a part of a table sorts the whole of it without its totals, and cells of which only some are a table's can't be
/// sorted. None without a table.
pub fn sorted_within_table(host: &HostState, area: GridArea) -> Option<Result<(GridArea, bool), String>> {
    let table = host.model().definitions().tables().iter().find(|table| table.area.intersection(area).is_some())?;
    let (first, last) = (table.area.first(), table.area.last());
    Some(if table.area.intersection(area) != Some(area) {
        Err("Only some of these cells are a table's".into())
    } else {
        CellKey::new(area.sheet(), last.row() - table.totals_rows, last.column())
            .map_err(|why| why.to_string())
            .and_then(|last| GridArea::new(first, last).map_err(|why| why.to_string()))
            .map(|area| (area, table.header_rows > 0))
    })
}

/// The part of `area` that a sort can change where it holds whole columns or rows: the rows and columns past the last used
/// one are empty, and those stay last. `looks` counts formatted cells without content among the used rows, for a sort by
/// colors. What `keep` names stays inside.
pub(crate) fn sortable_part(host: &HostState, area: GridArea, looks: bool, keep: &[CellKey]) -> GridArea {
    let whole_rows = area.last().column() == calc_value::MAX_COLUMNS;
    if area.last().row() != calc_value::MAX_ROWS && !whole_rows {
        return area;
    }
    let sheet = area.sheet();
    let formatted = host.extent_used(sheet, false, false);
    let held = if looks { formatted } else { host.used_area(sheet) };
    let merged = host.merged_areas(sheet).into_iter().filter(|merged| merged.intersection(area).is_some());
    let mut row = merged.clone().chain(held).map(|used| used.last().row()).max().unwrap_or(1);
    let mut column = merged.chain(formatted).map(|used| used.last().column()).max().unwrap_or(1);
    for at in keep.iter().filter(|at| area.contains(**at)) {
        (row, column) = (row.max(at.row()), column.max(at.column()));
    }
    let row = row.clamp(area.first().row(), area.last().row());
    let column = column.clamp(area.first().column(), area.last().column());
    CellKey::new(sheet, row, column).ok().and_then(|last| GridArea::new(area.first(), last).ok()).unwrap_or(area)
}

#[allow(clippy::too_many_arguments)]
fn sort_rows(
    host: &HostState,
    area: GridArea,
    keys: &[SortKey],
    header: bool,
    revision: u64,
    options: &SortOptions,
    order: RowOrder<'_>,
) -> Result<(Vec<CellEdit>, BTreeMap<u32, u32>), String> {
    let unavailable =
        |detail: &str| {
            let action = if matches!(order, RowOrder::Given(_)) { "Removing duplicates from" } else { "Sorting" };
            format!("{action} {detail} is not modelled (dc-971p); nothing was changed")
        };
    if revision != host.revision().get() {
        return Err("The workbook changed before sorting; select the range again".into());
    }
    if keys.is_empty() || keys.len() > 32 {
        return Err("Choose 1 to 32 sort keys".into());
    }
    let mut columns = BTreeSet::new();
    for (index, key) in keys.iter().enumerate() {
        if !(area.first().column()..=area.last().column()).contains(&key.column) {
            return Err("Every sort column must lie in the selected range".into());
        }
        // Several colors of one column may follow each other.
        if options.mark(index).is_none() && !columns.insert(key.column) {
            return Err("Choose each sort column only once".into());
        }
    }
    let first = area.first().row() + u32::from(header);
    if first > area.last().row() {
        return Err("Select at least one data row below the header".into());
    }
    let looks = matches!(order, RowOrder::MarkFirst(..)) || (0..keys.len()).any(|index| options.mark(index).is_some());
    let kept: Vec<CellKey> = keys.iter().filter_map(|key| CellKey::new(area.sheet(), first, key.column).ok()).collect();
    let area = sortable_part(host, area, looks, &kept);
    let data = GridArea::new(
        CellKey::new(area.sheet(), first, area.first().column()).unwrap(),
        area.last(),
    )
    .unwrap();
    // The header never receives a copied row. Check intersecting array
    // owners below, once we know which data rows cannot be written.
    crate::copy::check_destination_bounds(host, data).map_err(|e| e.to_string())?;
    let block_height = check_sorted_merges(host, data, keys)?;
    for table in host
        .model()
        .definitions()
        .tables()
        .iter()
        .filter(|t| t.area.intersection(data).is_some())
    {
        let top = table
            .area
            .first()
            .row()
            .checked_add(table.header_rows)
            .ok_or_else(|| unavailable("invalid table boundaries"))?;
        let bottom = table
            .area
            .last()
            .row()
            .checked_sub(table.totals_rows)
            .ok_or_else(|| unavailable("invalid table boundaries"))?;
        let complete = table.header_rows <= 1
            && table.totals_rows <= 1
            && top <= bottom
            && data.first().row() == top
            && data.last().row() == bottom
            && data.first().column() == table.area.first().column()
            && data.last().column() == table.area.last().column();
        if !complete {
            return Err(unavailable(
                "a partial table or its header/total cells; select the complete data body",
            ));
        }
    }
    // Excel Data Sort leaves hidden rows in place. Outline groups have separate rules.
    let mut fixed_rows: BTreeSet<u32> = host
        .model()
        .definitions()
        .auto_filter(area.sheet())
        .filter(|f| !f.unsupported && f.area.intersection(data).is_some())
        .map(|f| {
            let filtered = if let RowOrder::Refiltered(None, rows) = order { rows } else { &f.filtered_rows };
            filtered
                .iter()
                .copied()
                .filter(|r| (first..=area.last().row()).contains(r))
                .collect()
        })
        .unwrap_or_default();
    // A table's active filter leaves its filtered-out rows in place in the same way.
    for table in host.model().definitions().tables() {
        if table.area.sheet() == area.sheet() && table.area.intersection(data).is_some() {
            if let Some(filter) = &table.filter {
                let filtered = match order {
                    RowOrder::Refiltered(Some(part), rows) if table.part == part => rows,
                    _ => &filter.filtered_rows,
                };
                fixed_rows.extend(
                    filtered
                        .iter()
                        .copied()
                        .filter(|r| (first..=area.last().row()).contains(r)),
                );
            }
        }
    }
    let geometry = match order {
        // The filters' rows are counted above. A filter with conditions has shown what others hide in its range.
        RowOrder::Refiltered(part, _) if filter_decides(host, area.sheet(), part) => host.own_sheet_geometry(area.sheet()),
        _ => host.sheet_geometry(area.sheet()),
    };
    // A filter's own sort leaves its line of totals last, as the filter leaves it visible (Excel 16.0.20729).
    if !matches!(order, RowOrder::Given(_)) && !options.unremembered {
        fixed_rows.extend(
            host.model().definitions().auto_filter(area.sheet())
                .filter(|filter| !filter.unsupported && filter.area.contains(data.first()))
                // Reapply takes in the rows right below before it sorts, a total among them.
                .map(|filter| if filter.area.contains(data.last()) { filter.area } else { crate::filter::with_rows_below(host, filter.area) })
                .filter(|list| list.contains(data.last()))
                .and_then(|list| crate::filter::totals_row(host, list))
                .filter(|row| (first..=area.last().row()).contains(row)),
        );
    }
    // Duplicates go from hidden rows as from others (Excel 16.0.20729).
    if matches!(order, RowOrder::Given(_)) {
        fixed_rows.clear();
    } else if let Some(geometry) = &geometry {
        fixed_rows.extend(
            geometry
                .rows
                .range(first..=area.last().row())
                .filter_map(|(&row, format)| format.hidden.then_some(row)),
        );
        // A sheet that hides its rows by default hides those without a record too.
        if geometry.rows_hidden {
            fixed_rows.extend((first..=area.last().row()).filter(|&row| geometry.row_hidden(row)));
        }
    }
    if matches!(order, RowOrder::Given(_)) && (block_height > 1 || !fixed_rows.is_empty()) {
        return Err(unavailable("ranges with hidden rows or merged cells"));
    }
    // Exclude only wholly hidden owners. Outside the data rectangle use
    // worksheet visibility directly: adding those rows to fixed_rows would
    // put positions outside the sort into the permutation and metadata map.
    let fully_hidden = |extent: GridArea| {
        (extent.first().row()..=extent.last().row()).all(|row| {
            if (first..=data.last().row()).contains(&row) {
                fixed_rows.contains(&row)
            } else {
                geometry.as_ref().is_some_and(|g| g.row_hidden(row))
            }
        })
    };
    crate::copy::check_array_destination(host, data, fully_hidden).map_err(|e| e.to_string())?;
    if block_height > 1 && !fixed_rows.is_empty() {
        // A hidden anchor supplies no sort key. Skip the entire block
        // only if all of its covered rows are also hidden.
        for anchor in (first..=data.last().row()).step_by(block_height as usize) {
            if fixed_rows.contains(&anchor)
                && (anchor + 1..anchor + block_height).any(|row| !fixed_rows.contains(&row))
            {
                return Err(unavailable("merged blocks with hidden anchors and visible covered rows"));
            }
        }
    }
    // A complete visible outline needs no block move or metadata rewrite
    // when the stable permutation fixes every detail and summary row. Do
    // not exclude these rows from ordering: that could hide a group move.
    // The permutation below visits each row of a vertical merge, including
    // covered rows that might themselves be the outline summary.
    let mut outlined = BTreeSet::new();
    let mut boundary_record = false;
    for group in host
        .model()
        .definitions()
        .axis_layouts()
        .outline_groups(area.sheet(), Axis::Rows)
    {
        let start = group.first.min(group.summary);
        let end = group.last.max(group.summary);
        let from = start.max(first);
        let to = end.min(data.last().row());
        if from > to {
            continue;
        }
        // Hidden rows already stay in place. Count all rows of a
        // vertical merge as one record when only detail is selected.
        let mut visible = (from..=to).filter(|row| !fixed_rows.contains(row));
        let Some(front) = visible.next() else { continue };
        if from != start || to != end {
            let back = visible.next_back().unwrap_or(front);
            let same_record = (front - first) / block_height == (back - first) / block_height;
            // When the summary is visible, the permutation below can
            // protect it and every selected detail just as for a complete
            // expanded group. A collapsed group exposes only its summary.
            let summary_visible = front == group.summary || back == group.summary;
            let supported = if group.collapsed {
                summary_visible && front == back
            } else {
                summary_visible || same_record
            };
            if !supported {
                return Err(unavailable("partial outline groups"));
            }
            boundary_record = true;
            outlined.extend(from..=to);
            continue;
        }
        if group.collapsed {
            return Err(unavailable("collapsed outline groups"));
        }
        // In an expanded group the hidden rows already map to themselves.
        // Check every remaining detail and the summary against the actual
        // permutation, including covered rows of a visible merge.
        outlined.extend(start..=end);
    }
    // Keep the partial-group refusal unless there are at least two visible
    // records to sort outside the outline. Count a vertical merge just once,
    // and exclude the entire tile if any of its rows belongs to the group.
    if boundary_record {
        let mut records = (first..=data.last().row()).step_by(block_height as usize).filter(|&row| {
            !fixed_rows.contains(&row) && outlined.range(row..row + block_height).next().is_none()
        });
        if records.nth(1).is_none() {
            return Err(unavailable("partial outline groups"));
        }
    }
    // CopySnapshot relocates a whole legacy array or dynamic anchor with its row.
    // Check both authored and live bounds: the two may differ after recalc.
    // A visible owner that cannot be copied can still stay put if the
    // calculated permutation fixes every row.
    let mut stationary = BTreeSet::new();
    let mut require_stationary = |extent: GridArea, blocked: bool| {
        let rows = extent.first().row()..=extent.last().row();
        // A blocker outside the sort could affect the intended spill.
        // Keep the full selection requirement for obstructed ranges.
        if blocked && (!data.contains(extent.first()) || !data.contains(extent.last())) {
            return Err(unavailable("partly selected array formulas"));
        }
        if fully_hidden(extent) {
            return Ok(());
        }
        let partly_hidden = fixed_rows.range(rows.clone()).next().is_some();
        // A visible, live array anchor can supply keys like any other
        // visible row. Hidden members stay fixed and the permutation must
        // leave every visible member in place too. Keep the key refusal
        // for hidden anchors and for an obstructed spill's intended range.
        if partly_hidden && (blocked || fixed_rows.contains(&extent.first().row()))
            && keys.iter().any(|key| {
                (extent.first().column()..=extent.last().column()).contains(&key.column)
            })
        {
            return Err(unavailable("partly hidden array formulas"));
        }
        stationary.extend(rows);
        Ok(())
    };
    for array in host.model().definitions().arrays_meeting(data) {
        let area = host.array_extent(array);
        if area.row_count() > 1 && area.intersection(data).is_some() {
            require_stationary(area, false)?;
        }
        // Even a single-row blocked spill needs its entire intended range
        // (including the blocker) to stay put. Reject stale engine bounds.
        if let Some(extent) = host.engine.blocked_spill_area(array.anchor()) {
            if host.blocked_spill_area(array.anchor()) != Some(extent) {
                return Err(unavailable("blocked array formulas without current results"));
            }
            // What blocks a spill of one row moves with it (Excel 16.0.20729, engine case ms-sortkeys-block).
            if extent.row_count() > 1 || !data.contains(extent.first()) || !data.contains(extent.last()) {
                require_stationary(extent, true)?;
            }
        }
    }
    for spill in host.engine.standing_spills() {
        let extent = spill.area();
        if extent.row_count() > 1 && extent.intersection(data).is_some() {
            require_stationary(extent, false)?;
        }
    }
    if host
        .model()
        .definitions()
        .unloaded_in(data)
        .next()
        .is_some()
    {
        return Err(unavailable("unloaded cell content"));
    }
    if host
        .model()
        .definitions()
        .auto_filter(area.sheet())
        .is_some_and(|filter| filter.area.intersection(data).is_some() && filter.unsupported)
    {
        return Err(unavailable("AutoFilter ranges with unread settings"));
    }
    sortable_extras(host, data, false).map_err(|what| unavailable(&what))?;
    let cells = (first..=data.last().row())
        .flat_map(|row| {
            keys.iter()
                .map(move |key| CellKey::new(area.sheet(), row, key.column).unwrap())
        })
        .collect();
    let page =
        crate::project(host, &crate::ProjectionRequest { cells }).map_err(|e| e.to_string())?;
    if page.cells().iter().any(|cell| {
        !matches!(cell.value(), crate::ProjectedValue::Empty) && cell.value().shown().is_none()
    }) {
        return Err(unavailable(
            "keys without current calculated values; calculate the range first",
        ));
    }
    if data.row_count() < 2 {
        return Ok((Vec::new(), BTreeMap::new()));
    }
    // The full projection above still has to be current. Only visible anchor
    // rows participate in the sort, so only their labels need to be rankable.
    let participates = |row: u32| !fixed_rows.contains(&row) && (row - first) % block_height == 0;
    let order_rows = match order {
        RowOrder::MarkFirst(at, kind) => rows_with_mark_first(host, data, at, kind)?,
        RowOrder::Given(rows) => rows.to_vec(),
        RowOrder::Values | RowOrder::Refiltered(..) => value_order(host, data, keys, &page, options, &fixed_rows, participates)?,
    };
    let mut edits = Vec::new();
    let mut rows = BTreeMap::new();
    // The sort key of a vertical merge is its anchor. Restrict the stable order to
    // the anchor rows, then move every row of each block by the same displacement.
    // All merge rectangles remain in place because the tiles are identical.
    // Expand both sides from visible anchors. Omitting individual
    // hidden covered rows on either side would shift all later pairs.
    let block = |row| row..row + block_height;
    let targets = (first..=data.last().row())
        .filter(|&row| participates(row))
        .flat_map(block);
    let sources = order_rows
        .into_iter()
        .filter(|&row| participates(row))
        .flat_map(block);
    for row in &fixed_rows {
        rows.insert(*row, *row);
    }
    for (source_row, target_row) in sources.zip(targets) {
        rows.insert(source_row, target_row);
        if source_row == target_row {
            continue;
        }
        if block_height > 1
            && (fixed_rows.contains(&source_row) || fixed_rows.contains(&target_row))
        {
            return Err(unavailable(
                "moving merged blocks with hidden or filtered rows",
            ));
        }
        if outlined.contains(&source_row) || outlined.contains(&target_row) {
            return Err(unavailable("moving outline groups or their summary rows"));
        }
        if stationary.contains(&source_row) || stationary.contains(&target_row) {
            return Err(unavailable("moving multirow or blocked array formulas"));
        }
        // A stationary formula is never copied. Its qualified references stay
        // bound at their original address, including in an array or merge.
        for col in data.first().column()..=data.last().column() {
            let at = CellKey::new(data.sheet(), source_row, col).unwrap();
            if let Some(crate::CellInput::Formula(formula)) = host.model().cell(at)
                && !sort_formula_supported(formula)
            {
                return Err(unavailable("a formula that names a span of sheets"));
            }
        }
        let band = |row| {
            GridArea::new(
                CellKey::new(area.sheet(), row, data.first().column()).unwrap(),
                CellKey::new(area.sheet(), row, data.last().column()).unwrap(),
            )
            .unwrap()
        };
        // A legacy array owns every member until cleared as a whole. Snapshot reads
        // still see the original inputs, even when another row targets this band first.
        for array in host.model().definitions().arrays_meeting(band(target_row)) {
            if array.kind() == calc_doc_model::ArrayKind::Legacy {
                edits.push(CellEdit::Clear { area: array.area() });
            }
        }
        edits.extend(
            crate::CopySnapshot::sorted_edits(host, band(source_row), band(target_row))
                .map_err(|e| e.to_string())?,
        );
    }
    crate::copy::keep_borders(host, &mut edits);
    crate::copy_metadata::permute_lines(host, data, &rows, false, &mut edits).map_err(|e| e.to_string())?;
    // A table remembers its last sort (Excel draws it on the header's arrows, and Reapply repeats it).
    if !matches!(order, RowOrder::Given(_)) && !options.unremembered {
        let first_mark = match order {
            RowOrder::MarkFirst(at, kind) => crate::filter::cell_marks(host, at.sheet(), &[at], kind)?.pop().map(|mark| match mark {
                crate::filter::CellMark::Color(color) if kind == MarkKind::Font => SortMark::Font(color),
                crate::filter::CellMark::Color(color) => SortMark::Fill(color),
                crate::filter::CellMark::Icon(icon) => SortMark::Icon(icon),
            }),
            _ => None,
        };
        let mut styles = None;
        let mut looks = Vec::with_capacity(keys.len());
        for index in 0..keys.len() {
            let mark = first_mark.as_ref().or_else(|| options.mark(index));
            let styles = mark.map(|_| &mut **styles.get_or_insert_with(|| Box::new((**host.styles()).clone())));
            looks.push(mark.zip(styles).map(|(mark, styles)| crate::filter::remembered_look(styles, mark)).transpose()?);
        }
        let remembered = |left: u32| -> Vec<SortedKey> {
            let key = |(index, key): (usize, &SortKey)| SortedKey {
                column: key.column - left,
                descending: key.descending,
                list: options.custom_orders.get(index).cloned().unwrap_or_default(),
                look: looks[index].clone(),
                case_sensitive: options.case_sensitive,
                texts_as_numbers: options.texts_as_numbers.get(index) == Some(&true),
            };
            keys.iter().enumerate().map(key).collect()
        };
        let unchanged = edits.len();
        let mut tables = host.model().definitions().tables().to_vec();
        for table in tables.iter_mut().filter(|table| table.area.intersection(data).is_some()) {
            table.sorted = remembered(table.area.first().column());
        }
        if tables != host.model().definitions().tables() {
            edits.push(CellEdit::Tables(tables));
        }
        // The filter of a sheet remembers a sort of its own list too.
        if let Some(filter) = host.model().definitions().auto_filter(data.sheet())
            && !filter.unsupported
            && (data.last() == filter.area.last()
                || matches!(order, RowOrder::MarkFirst(..)) && header && data.last() == crate::filter::with_rows_below(host, filter.area).last())
            && (data.first().row(), data.first().column()) == (filter.area.first().row() + 1, filter.area.first().column())
        {
            let mut now = filter.clone();
            now.sorted = remembered(0);
            let list = GridArea::new(now.area.first(), data.last()).map_err(|why| why.to_string())?;
            now.taken_in += list.row_count() - now.area.row_count();
            now.area = list;
            if now != *filter {
                edits.push(CellEdit::AutoFilter { sheet: data.sheet(), filter: Some(now) });
            }
        }
        // The formats of the colors, where something remembers them.
        if let Some(styles) = styles.filter(|styles| edits.len() > unchanged && **styles != **host.styles()) {
            edits.insert(unchanged, CellEdit::Styles(std::sync::Arc::new(*styles)));
        }
    }
    Ok((edits, rows))
}

/// Whether a sort of `data` can move what stands on its cells besides their content, or what of it can't move. Rules stay.
pub(crate) fn sortable_extras(host: &HostState, data: GridArea, across: bool) -> Result<(), String> {
    let sheet = data.sheet();
    let noted = |note: &calc_doc_model::ReviewNote| data.contains(note.at);
    let notes = host.model().definitions().review_notes(sheet);
    if !host.loaded.cell_sort_metadata_supported(sheet, notes.iter().any(noted)) {
        return Err("source cell decorations or worksheet objects".into());
    }
    let Some(places) = host.loaded.sheet_places(sheet) else {
        return Err("a sheet with drawings or settings that could not be read".into());
    };
    // What the model holds goes along; for the other objects of the file nothing says how.
    let unknown = crate::shift::objects_outside_model(host, sheet, &places);
    if unknown.iter().any(|object| crate::shift::on_one_line(*object, data, across)) {
        return Err("cells with a control or an object that can't be read in full".into());
    }
    let whole = |part: GridArea| if across { part.column_count() == data.column_count() } else { part.row_count() == data.row_count() };
    if host.current_areas(sheet, &places.settings).iter().filter_map(|range| range.intersection(data)).any(|part| !whole(part)) {
        return Err("a part of a range with sparklines or data bars".into());
    }
    if host.axis_edits.iter().any(|edit| edit.sheet() == sheet)
        && notes.iter().any(|note| noted(note) && matches!(note.source.as_ref(), Some(calc_doc_model::ReviewSource::Note { .. })))
    {
        return Err("notes after row or column edits; save and reopen first".into());
    }
    let review = host.sheet_review(sheet);
    if !review.unsupported.is_empty() || host.loaded.check_sorted_links(host.model(), sheet, &review.links).is_err() {
        return Err("cells with unread review fields or hyperlinks".into());
    }
    Ok(())
}

/// The data rows whose cell in `at`'s column shows the same color or icon as `at`, then the others, both in their
/// order: Excel's Put Selected Cell Color (Font Color, Formatting Icon) On Top.
fn rows_with_mark_first(
    host: &HostState,
    data: GridArea,
    at: CellKey,
    kind: MarkKind,
) -> Result<Vec<u32>, String> {
    let rows: Vec<_> = (data.first().row()..=data.last().row()).collect();
    let cells: Vec<_> = std::iter::once(at)
        .chain(
            rows.iter()
                .map(|row| CellKey::new(data.sheet(), *row, at.column()).unwrap()),
        )
        .collect();
    let mut marks = crate::filter::cell_marks(host, data.sheet(), &cells, kind)?;
    let wanted = marks.remove(0);
    if wanted == crate::filter::CellMark::Icon(None) {
        return Err("The selected cell has no icon.".into());
    }
    let (top, rest): (Vec<_>, Vec<_>) = rows
        .into_iter()
        .zip(marks)
        .partition(|(_, mark)| *mark == wanted);
    Ok(top.into_iter().chain(rest).map(|(row, _)| row).collect())
}

/// `formula` at `at` over the values the cells show, those the file holds among them.
pub(crate) fn evaluate_shown(host: &HostState, formula: &str, at: CellKey) -> Result<CalcValue, calc_engine::NotModeled> {
    let read = calc_engine::DetachedReadPolicy::DisplayedValues;
    let context = calc_engine::DetachedEvaluationContext::new(&host.engine, host.model(), read)?;
    calc_engine::DetachedFormula::compile_dynamic(host.model(), formula, at)?.evaluate_in(&context, at)
}

/// The data rows in the order of their keys' values, hidden rows included.
fn value_order(
    host: &HostState,
    data: GridArea,
    keys: &[SortKey],
    page: &crate::ProjectionPage,
    options: &SortOptions,
    fixed_rows: &BTreeSet<u32>,
    participates: impl Fn(u32) -> bool,
) -> Result<Vec<u32>, String> {
    let unavailable =
        |detail: &str| format!("Sorting {detail} is not modelled (dc-971p); nothing was changed");
    let first = data.first().row();
    let shown = keys.iter().enumerate().map(|(index, key)| rows_that_show(host, data, key, options.mark(index))).collect::<Result<Vec<_>, _>>()?;
    let leading = shown.iter().take_while(|rows| rows.is_some()).count();
    // Rows of the same rank keep the order of the keys that follow, so the first keys are put on top of it.
    let ranked = |mut rows: Vec<u32>| {
        rows.sort_by_key(|row| shown[..leading].iter().flatten().map(|on| on[(row - first) as usize]).map(std::cmp::Reverse).collect::<Vec<_>>());
        rows
    };
    if leading == keys.len() {
        return Ok(ranked((first..=data.last().row()).collect()));
    }
    let (case_widths, custom) = sort_option_keys(host, data, keys, page, options, participates)?;
    let count = data.row_count();
    let label = sort_label;
    // Empty keys stay last in both directions. Original row index is an explicit tie key.
    // Grid sorting treats all errors as equal. Normalise their codes through the evaluator,
    // whose SORTBY otherwise orders different error codes. No host comparator is introduced.
    let sequence = file_call_name(calc_catalogue::ported::arrays::SEQUENCE);
    let xmatch = file_call_name(calc_catalogue::lookup::XMATCH);
    let mut formula = format!(
        "{}({sequence}({count})",
        file_call_name(calc_catalogue::ported::arrays::SORTBY)
    );
    let first_key = formula.len();
    let mut sort_arguments = 3usize; // row indexes plus the final tie key/direction
    for (index, key) in keys.iter().enumerate() {
        let range = format!(
            "{}:{}",
            label(key.column, first),
            label(key.column, data.last().row())
        );
        let direction = if key.descending { -1 } else { 1 };
        if let Some(on) = &shown[index] {
            if index >= leading {
                let key = runs_key(on, &sequence, &xmatch).ok_or_else(|| unavailable("by a color after values in a column with that many changes of color"))?;
                formula.push_str(&key);
                sort_arguments += 2;
            }
            continue;
        }
        formula.push_str(&format!(",ISBLANK({range}),1"));
        sort_arguments += 2;
        // A list's own texts come first, in its order; all else stands after them and sorts as without a list, and
        // descending is the reverse of that (Excel 16.0.20625, dc-q4i5y).
        if let Some((list, entries)) = &custom[index] {
            let after = entries + 1;
            let place = if options.case_sensitive {
                let own = format!("IF(ISTEXT({range}),IFERROR(--EXACT({range},{list}),0),0)");
                format!("MOD(MMULT({own},{sequence}({entries}))+{entries},{after})+1")
            } else {
                format!("IFERROR({xmatch}({range},{list},0),{after})")
            };
            formula.push_str(&format!(",IF(ISBLANK({range}),0,{place}),{direction}"));
            sort_arguments += 2;
        }
        if case_widths[index] > 0 {
            formula.push_str(&format!(
                ",IF(ISTEXT({range}),1,IF(ISNUMBER({range}),0,IF(ISLOGICAL({range}),2,3))),{direction},\
                IF(ISTEXT({range}),0,IFERROR({range},NA())),{direction}"
            ));
            sort_arguments += 4;
            for position in 1..=case_widths[index] {
                formula.push_str(&format!(
                    ",IF(ISTEXT({range}),IFERROR(CODE(LOWER(MID({range},{position},1))),0),0),{direction},\
                    IF(ISTEXT({range}),IFERROR(CODE(MID({range},{position},1))<91,FALSE),FALSE),{direction}"
                ));
                sort_arguments += 4;
            }
        } else {
            let compared = if options.texts_as_numbers.get(index) == Some(&true) {
                format!("IF(ISTEXT({range}),IFERROR(VALUE({range}),{range}),{range})")
            } else {
                range.clone()
            };
            formula.push_str(&format!(",IFERROR({compared},NA()),{direction}"));
            sort_arguments += 2;
        }
    }
    if sort_arguments > 255 {
        return Err(unavailable("case-sensitive keys beyond 255 sort arguments"));
    }
    formula.push_str(&format!(",{sequence}({count}),1)"));
    let length = formula.encode_utf16().count();
    if length > 8192 {
        return Err(unavailable(
            "custom or case-sensitive keys beyond the formula-length limit",
        ));
    }
    // A hidden label can have unknown collation. Give each hidden text row
    // a distinct leading key and all other rows zero. SORTBY then never
    // compares those labels, even with one another. Keep the existing sort
    // for comparable ranges too large for this additional key.
    if !fixed_rows.is_empty() && sort_arguments + 2 <= 255 {
        let hidden_labels: BTreeSet<_> = page.cells().iter().filter_map(|cell| {
            let row = cell.at().row();
            let text = fixed_rows.contains(&row) && cell.value().shown().is_some_and(|value| value.as_text().is_some());
            text.then_some(row - first + 1)
        }).collect();
        let encode = |positions: &BTreeSet<u32>| {
            hidden_row_sort_key(positions, count, 8192 - length, &sequence, &xmatch)
        };
        // A single hidden spill may alternate text with thousands of numbers.
        // If the text positions do not fit, isolating all fixed rows has the
        // same effect on visible rows and can take just two boundaries.
        let key = encode(&hidden_labels).or_else(|| {
            if hidden_labels.is_empty() || hidden_labels.len() == fixed_rows.len() {
                return None;
            }
            encode(&fixed_rows.iter().map(|row| row - first + 1).collect())
        }).or_else(|| {
            // If neither positions nor run boundaries fit, pack six flags
            // per printable ASCII character. Codes 48..111 avoid quotes.
            // CODE(MID(...)) recovers the flags even for non-numeric text.
            // Keep each text literal within Excel's 255-character limit.
            let remaining = 8192 - length;
            let (&start, &end) = (hidden_labels.first()?, hidden_labels.last()?);
            let rows = format!("{sequence}({count})");
            let packed = |origin: u32, last: u32, bounded: bool| {
                let digits = (last - origin + 1).div_ceil(6) as usize;
                if digits > remaining {
                    return None;
                }
                let mut mask = vec![b'0'; digits];
                for &row in &hidden_labels {
                    let index = (row - origin) as usize;
                    mask[index / 6] += 1 << (index % 6);
                }
                let mask = mask.chunks(255).map(|part| std::str::from_utf8(part).expect("ASCII flags"))
                    .collect::<Vec<_>>().join("\"&\"");
                let code = format!("CODE(MID(\"{mask}\",INT(({rows}-{origin})/6)+1,1))");
                // Outside the encoded interval MID has an invalid start or
                // returns empty text. Both mean no flags (ASCII '0').
                let code = if bounded { format!("IFERROR({code},48)") } else { code };
                let key = format!(",MOD(INT(({code}-48)/2^MOD({rows}-{origin},6)),2)*{rows},1");
                (key.len() <= remaining).then_some(key)
            };
            // Keep the shorter expression for dense masks. Long leading and
            // trailing runs of visible rows need no space in a sparse mask.
            packed(1, count, false).or_else(|| packed(start, end, true))
        });
        if let Some(key) = key {
            formula.insert_str(first_key, &key);
        }
    }
    let value = evaluate_shown(host, &formula, data.first())
        .map_err(|e| format!("Sort could not calculate the row order (dc-971p): {e}"))?;
    let calc_value::CoreRef::Array(order) = value.core_ref() else {
        return Err(match value.core_ref() {
            calc_value::CoreRef::Error(code) => format!(
                "Sort could not calculate the row order: {} (dc-971p)",
                code.excel_spelling()
            ),
            _ => "Sort did not return a row order (dc-971p)".into(),
        });
    };
    if order.shape().rows != count as usize || order.shape().cols != 1 {
        return Err("Sort returned an unexpected row count (dc-971p)".into());
    }
    let mut seen = BTreeSet::new();
    // The order of the whole range, then only its visible rows: a stable sort of the whole
    // restricted to a subset is the sort of that subset. Hidden rows map to themselves.
    let mut order_rows = Vec::with_capacity(count as usize);
    for index in 0..count {
        let Some(calc_value::CoreRef::Number(number)) =
            order.get(index as usize, 0).map(|v| v.core_ref())
        else {
            return Err("Sort did not return numeric row positions (dc-971p)".into());
        };
        if number < 1.
            || number > f64::from(count)
            || number.fract() != 0.
            || !seen.insert(number as u32)
        {
            return Err("Sort returned invalid row positions (dc-971p)".into());
        }
        order_rows.push(first + number as u32 - 1);
    }
    Ok(ranked(order_rows))
}

/// For a key that looks at a color or an icon, which data rows it puts first; None for a key that compares values.
fn rows_that_show(host: &HostState, data: GridArea, key: &SortKey, mark: Option<&SortMark>) -> Result<Option<Vec<bool>>, String> {
    let Some(mark) = mark else { return Ok(None) };
    let cells: Vec<_> = (data.first().row()..=data.last().row())
        .map(|row| CellKey::new(data.sheet(), row, key.column).expect("a cell of the sorted range"))
        .collect();
    let marks = crate::filter::cell_marks(host, data.sheet(), &cells, mark_kind(mark))?;
    Ok(Some(marks.iter().map(|shown| mark_shown(mark, shown) != key.descending).collect()))
}

/// A sort key that puts the rows marked `on` before the others, by the places where the marking changes.
fn runs_key(on: &[bool], sequence: &str, xmatch: &str) -> Option<String> {
    let changes: Vec<_> = (0..on.len()).filter(|&at| on[at] != (at > 0 && on[at - 1])).map(|at| (at + 1).to_string()).collect();
    if changes.is_empty() {
        return Some(String::new());
    }
    let key = format!(",MOD(IFERROR({xmatch}({sequence}({}),{{{}}},-1,2),0),2),-1", on.len(), changes.join(";"));
    (key.len() <= 8192).then_some(key)
}

/// Give the specified hidden rows distinct numeric keys, with zero for every other row.
/// Positions are one-based relative to the data, excluding any header.
fn hidden_row_sort_key(
    hidden: &BTreeSet<u32>,
    count: u32,
    remaining: usize,
    sequence: &str,
    xmatch: &str,
) -> Option<String> {
    if hidden.is_empty() {
        return None;
    }
    let rows = format!("{sequence}({count})");
    let fits = |key: String| (key.len() <= remaining).then_some(key);
    if hidden.len() == count as usize {
        return fits(format!(",{rows},1"));
    }
    let positions = |values: &BTreeSet<u32>| values.iter().map(u32::to_string).collect::<Vec<_>>().join(";");
    if hidden.len() * 2 <= remaining {
        let list = positions(hidden);
        if let Some(key) = fits(format!(",IFERROR({xmatch}({rows},{{{list}}},0,2),0),1")) {
            return Some(key);
        }
    }
    if (count as usize - hidden.len()) * 2 <= remaining {
        let others = (1..=count).filter(|n| !hidden.contains(n)).collect();
        let list = positions(&others);
        if let Some(key) = fits(format!(",IF(ISNUMBER({xmatch}({rows},{{{list}}},0,2)),0,{rows}),1")) {
            return Some(key);
        }
    }
    // Long spills can overflow both lists. Encode each run by its start
    // and exclusive end. The last boundary at or before a position has an
    // odd ordinal inside a run, even outside (zero before the first run).
    let mut bounds = Vec::new();
    for &row in hidden {
        if let Some(end) = bounds.last_mut() && *end == row {
            *end = row + 1;
        } else {
            bounds.extend([row, row + 1]);
            if bounds.len() * 2 > remaining {
                return None;
            }
        }
    }
    let list = bounds.iter().map(u32::to_string).collect::<Vec<_>>().join(";");
    fits(format!(",MOD(IFERROR({xmatch}({rows},{{{list}}},-1,2),0),2)*{rows},1"))
}

fn check_sorted_merges(host: &HostState, data: GridArea, keys: &[SortKey]) -> Result<u32, String> {
    let merges = host.merged_areas(data.sheet());
    let mut merges = merges
        .iter()
        .filter(|area| area.intersection(data).is_some());
    let Some(first) = merges.next() else {
        return Ok(1);
    };
    let width = first.column_count();
    let height = first.row_count();
    let start = data.first().column();
    let mut anchors = BTreeSet::new();
    // https://learn.microsoft.com/troubleshoot/office/excel/error-sort-a-range-merged-cell
    // All cells must be merged with identical row and column counts.
    for area in std::iter::once(first).chain(merges) {
        if area.row_count() != height
            || area.column_count() != width
            || !data.contains(area.first())
            || !data.contains(area.last())
            || (area.first().row() - data.first().row()) % height != 0
            || (area.first().column() - start) % width != 0
            || !anchors.insert(area.first())
        {
            return Err(crate::tables::says::MERGED_SIZES.into());
        }
    }
    if anchors.len() as u64 * u64::from(width) * u64::from(height) != data.cell_count() {
        return Err(crate::tables::says::MERGED_SIZES.into());
    }
    if keys.iter().any(|key| (key.column - start) % width != 0) {
        return Err(
            "Sorting by a covered column of a merged cell is not modelled (dc-971p.64)".into(),
        );
    }
    Ok(height)
}

// An admitted qualifier identifies one cell on another worksheet. The reference must
// stay fixed on every axis where the formula can be relocated: rebasing conditional-format
// fragments can move their origin down and across. Use the canonical binder and copy relocator for the check.
pub(crate) fn rule_references_supported(
    host: &HostState,
    formula: &crate::FormulaText,
    at: CellKey,
) -> bool {
    use calc_fml::syntax::{SyntaxChild, SyntaxKind};
    let tree = calc_fml::parse_formula(&format!("={}", formula.text().to_string_lossy()));
    if !tree.diagnostics().is_empty() {
        return false;
    }
    let step = |index, maximum| {
        if index < maximum {
            index + 1
        } else {
            index - 1
        }
    };
    let probe = CellKey::new(
        at.sheet(),
        step(at.row(), crate::value::MAX_ROWS),
        step(at.column(), crate::value::MAX_COLUMNS),
    )
    .unwrap();
    let mut nodes = vec![(tree.root(), false)];
    while let Some((node, mut reference_operator)) = nodes.pop() {
        // A range endpoint can be a call. Keep reference checks on every
        // possible source, including unchosen branches. Value arguments
        // still undergo the normal qualifier, nested range and spill checks.
        if reference_operator && node.kind() == SyntaxKind::CallExpr
            && let [SyntaxChild::Token(name), SyntaxChild::Node(args)] = node.children()
            && args.kind() == SyntaxKind::ArgumentList
        {
            let source: fn(usize) -> bool = match name.text().to_ascii_uppercase().as_str() {
                // TRIMRANGE takes its reference from the first argument.
                // Row and column trim modes are values, like INDEX selectors.
                "INDEX" | "OFFSET" | "TRIMRANGE" | "_XLFN.TRIMRANGE" => |i| i == 0,
                "IF" | "CHOOSE" => |i| i != 0,
                // Both the address text and the optional A1 flag are values.
                "INDIRECT" => |_| false,
                // The lookup value, search vector and match/search modes
                // never supply the endpoint. Protect both possible results,
                // including the fallback even when the lookup succeeds.
                "XLOOKUP" | "_XLFN.XLOOKUP" => |i| !matches!(i, 0 | 1 | 4 | 5),
                _ => |_| true,
            };
            nodes.extend(args.child_nodes().enumerate().map(|(i, arg)| (arg, source(i))));
            continue;
        }
        match node.kind() {
            _ if names_sheet_span(node) => return false,
            // The authored file form of A1# is a call. Its argument still names
            // a spill, even if the spill is currently empty or only one cell wide.
            SyntaxKind::CallExpr
                if matches!(node.children().first(), Some(SyntaxChild::Token(name))
                    if name.text().eq_ignore_ascii_case("_xlfn.ANCHORARRAY")) =>
            {
                reference_operator = true;
            }
            // Percent consumes a scalar value. Unlike the postfix spill operator,
            // it does not turn a fixed qualified operand into a range reference.
            SyntaxKind::PostfixExpr
                if matches!(node.children(), [SyntaxChild::Node(_), SyntaxChild::Token(op)]
                    if op.kind() == calc_fml::syntax::TokenKind::Percent) => {}
            SyntaxKind::RangeExpr
            | SyntaxKind::TrimRangeExpr
            | SyntaxKind::IntersectionExpr
            | SyntaxKind::UnionExpr
            | SyntaxKind::PostfixExpr => reference_operator = true,
            SyntaxKind::QualifiedReferenceExpr => {
                if reference_operator {
                    return false;
                }
                let Some((_, target)) = calc_fml::reference::qualified_name(node) else {
                    return false;
                };
                // '$' distinguishes fixed-axis references from defined names. Binding
                // must also resolve the text to a valid cell.
                if !target.text().contains('$') {
                    return false;
                }
                let source = node.text();
                let source = source.trim();
                let crate::ReferenceTarget::Area(target) = host.resolve_reference_text(at, source)
                else {
                    return false;
                };
                if target.sheet() == at.sheet()
                    || target.row_count() != 1
                    || target.column_count() != 1
                {
                    return false;
                }
                let Some(crate::CellInput::Formula(reference)) =
                    crate::interpret_entry(&format!("={source}")).ok().flatten()
                else {
                    return false;
                };
                if calc_engine::relocate_formula(host.model(), &reference, at, probe).as_ref()
                    != Some(&reference)
                {
                    return false;
                }
            }
            _ => {}
        }
        nodes.extend(node.children().iter().filter_map(|child| match child {
            SyntaxChild::Node(node) => Some((node, reference_operator)),
            _ => None,
        }));
    }
    // A reference operator enclosing a qualifier is refused above. An independent local
    // range elsewhere in the formula does not alter a fixed qualified scalar's binding.
    true
}

/// Whether `node` is a reference over a run of sheets, also one in quotes (`'Results:East End'!B1`), which reads as the
/// name of one sheet. The path of another workbook may have a colon too.
fn names_sheet_span(node: &calc_fml::syntax::SyntaxNode) -> bool {
    use calc_fml::syntax::{SyntaxKind, TokenKind};
    match node.kind() {
        SyntaxKind::SheetSpan3DReferenceExpr => true,
        SyntaxKind::QualifiedReferenceExpr => node.tokens().first().is_some_and(|sheet| {
            let name = sheet.text().rsplit(']').next().unwrap_or_default();
            sheet.kind() == TokenKind::QuotedIdentifier && name.contains(':') && !name.contains(['\\', '/'])
        }),
        _ => false,
    }
}

/// Whether a sort can move `formula`: any that reads as a formula, except one that names a span of sheets.
pub(crate) fn sort_formula_supported(formula: &crate::FormulaText) -> bool {
    let tree = calc_fml::parse_formula(&format!("={}", formula.text().to_string_lossy()));
    let mut nodes = vec![tree.root()];
    while let Some(node) = nodes.pop() {
        if names_sheet_span(node) {
            return false;
        }
        nodes.extend(node.child_nodes());
    }
    tree.diagnostics().is_empty()
}

pub(crate) fn sort_label(column: u32, row: u32) -> String {
    let mut col = column;
    let mut chars = Vec::new();
    while col > 0 {
        chars.push(char::from(b'A' + ((col - 1) % 26) as u8));
        col = (col - 1) / 26;
    }
    format!("{}{}", chars.into_iter().rev().collect::<String>(), row)
}

/// Additional keys use ordinary worksheet functions in the same detached evaluation as Sort.
/// Case-sensitive ASCII order follows Microsoft's character-by-character a,A,b,B sequence:
/// https://support.microsoft.com/en-us/excel/sort-data-in-a-range-or-table-in-excel
fn sort_option_keys(
    host: &HostState,
    data: GridArea,
    keys: &[SortKey],
    page: &crate::ProjectionPage,
    options: &SortOptions,
    participates: impl Fn(u32) -> bool,
) -> Result<(Vec<usize>, Vec<Option<(String, usize)>>), String> {
    let unavailable =
        |detail: &str| format!("Sorting {detail} is not modelled (dc-971p); nothing changed");
    let compared = || page.cells().iter().filter(|cell| participates(cell.at().row()));
    let mut widths = vec![0; keys.len()];
    if options.case_sensitive {
        for cell in compared() {
            let value = cell.value().shown();
            if let Some(text) = value.as_deref().and_then(|v| v.as_text()) {
                let units = text.utf16_code_units();
                if units.len() > 52
                    || units
                        .iter()
                        .any(|u| !u8::try_from(*u).is_ok_and(|c| c.is_ascii_alphanumeric()))
                {
                    return Err(unavailable(
                        "case-sensitive labels outside 52 ASCII letters or digits",
                    ));
                }
                let of_values = |(index, key): (usize, &SortKey)| options.mark(index).is_none() && key.column == cell.at().column();
                let Some(index) = keys.iter().enumerate().position(of_values) else { continue };
                widths[index] = widths[index].max(units.len());
            }
        }
    }
    let lists = keys
        .iter()
        .enumerate()
        .map(|(index, _)| match options.custom_orders.get(index) {
            Some(order) if !order.is_empty() => {
                custom_order_list(host, data, order).map(|list| Some((list, order.len())))
            }
            _ => Ok(None),
        })
        .collect::<Result<_, _>>()?;
    Ok((widths, lists))
}

/// A custom order as a row of texts, once its entries are known to be distinct.
fn custom_order_list(host: &HostState, data: GridArea, order: &[String]) -> Result<String, String> {
    if order.len() > 32
        || order.iter().any(String::is_empty)
        || order.join("\n").encode_utf16().count() > 255
    {
        return Err(
            "Enter 1 to 32 nonempty custom entries, at most 255 characters in total (dc-971p)"
                .into(),
        );
    }
    let list = format!(
        "{{{}}}",
        order
            .iter()
            .map(|s| format!("\"{}\"", s.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(",")
    );
    let evaluate = |text: &str| {
        evaluate_shown(host, text, data.first())
            .map_err(|e| format!("Custom order could not be calculated (dc-971p): {e}"))
    };
    let xmatch = file_call_name(calc_catalogue::lookup::XMATCH);
    let unique = evaluate(&format!("{xmatch}({list},{list},0)"))?;
    let distinct =
        match unique.core_ref() {
            calc_value::CoreRef::Array(positions) => positions.shape().cols == order.len()
                && positions.shape().rows == 1
                && positions.iter_row_major().enumerate().all(
                    |(i, v)| matches!(v.core_ref(),calc_value::CoreRef::Number(n)if n==(i+1)as f64),
                ),
            calc_value::CoreRef::Number(n) => order.len() == 1 && n == 1.,
            _ => false,
        };
    if !distinct {
        return Err(
            "Every custom entry must be distinct, ignoring case (dc-971p); nothing changed".into(),
        );
    }
    Ok(list)
}

/// A measured function's name as a file writes its call (`_xlfn.XMATCH`), from the catalogue.
pub(crate) fn file_call_name(id: calc_catalogue::FunctionId) -> String {
    calc_catalogue::file_call_name_by_id(id).expect("a function with a measured file form")
}
