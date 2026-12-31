//! Authored chart definitions, independent of document I/O and calculation.

/// A point of the sheet: a zero-based column and row, as the drawing part counts them, and the
/// offsets into that cell in EMU (914,400 to the inch; 9,525 to a pixel at 96 dots per inch).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DrawingPoint {
    pub column: u32,
    pub column_offset: i64,
    pub row: u32,
    pub row_offset: i64,
}

/// Where a chart's frame is on the sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChartAnchor {
    /// `xdr:twoCellAnchor`: its top-left and bottom-right corners.
    TwoCell {
        from: DrawingPoint,
        to: DrawingPoint,
    },
    /// `xdr:oneCellAnchor`: its top-left corner and its size in EMU.
    OneCell {
        from: DrawingPoint,
        width: i64,
        height: i64,
    },
    /// `xdr:absoluteAnchor`: its position and size in EMU.
    Absolute {
        x: i64,
        y: i64,
        width: i64,
        height: i64,
    },
}

/// A series' name, categories or values: the formula Excel keeps (`c:f`) and the points it cached
/// with it (`c:pt`, by index; a point the cache leaves out is `None`), or a literal's points.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChartData {
    pub formula: Option<String>,
    pub cache: Vec<Option<String>>,
    /// Whether the cache is numbers (`c:numRef`, `c:numLit`) rather than text.
    pub numeric: bool,
}

/// One `c:trendline` of a series (dc-zjsg.6), as the file states it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChartTrendline {
    /// `trendlineType`: `linear`, `exp`, `log`, `poly`, `power` or `movingAvg`.
    pub kind: String,
    /// `order` of a polynomial (2 to 6), `period` of a moving average.
    pub order: Option<u32>,
    pub period: Option<u32>,
    /// `forward` and `backward`: how far past the data it is drawn, in x units; `intercept`: where it is held to
    /// cross the value axis.
    pub forward: Option<String>,
    pub backward: Option<String>,
    pub intercept: Option<String>,
    /// Its equation and its R² stand beside the line (`c:dispEq`, `c:dispRSqr`).
    pub shows_equation: bool,
    pub shows_r_squared: bool,
    /// What its line is drawn with. A color is `RRGGBB` or a scheme color's name.
    pub paint: ChartPaint,
    /// `c:name`: a name of its own, in the place of the one that says its kind and series (dc-3zb90).
    pub name: Option<String>,
    /// `c:trendlineLbl`'s `c:numFmt`: the number format of its equation, unless that is `General` (dc-3zb90).
    pub label_format: Option<String>,
}

/// What a `c:dLbls` shows (dc-zjsg.6), for drawing: the parts of each label, where it sits and what separates its
/// parts. Label text formatting is not held.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChartLabels {
    pub value: bool,
    pub category: bool,
    pub series: bool,
    pub percent: bool,
    /// `dLblPos`: `bestFit`, `ctr`, `inEnd`, `inBase`, `outEnd`, `t`, `b`, `l`, `r`.
    pub position: Option<String>,
    /// `separator`.
    pub separator: Option<String>,
    /// `delete`: no labels at all.
    pub deleted: bool,
    /// `numFmt`: the format code and whether it is `sourceLinked` (dc-oxh8w.29).
    pub number_format: Option<(String, bool)>,
    /// `txPr`: how the labels are written, where they say so themselves.
    pub text: ChartTextStyle,
    /// `spPr`: what is behind and around each label. Labels that say they have neither fill nor line say nothing here.
    pub paint: ChartPaint,
    /// The `c:dLbl` overrides of single points, by `c:idx` (dc-zjsg.6): each with its own parts, position and separator
    /// (dc-3zb90).
    pub points: Vec<(u32, ChartLabels)>,
    /// The cell a single point's label shows (`c:tx/c:strRef`), with the text the file cached; without a formula the text
    /// is the label's own (`c:tx/c:rich`).
    pub source: Option<ChartData>,
    /// How far a single point's label was moved from its own place (`c:layout`): right and down, as parts of the chart's
    /// width and height.
    pub moved: Option<(String, String)>,
    /// `showLeaderLines`: lines from labels that were moved to their points.
    pub leaders: bool,
    /// `leaderLines/spPr`: what those lines are drawn with.
    pub leader_paint: ChartPaint,
    /// `txPr/a:bodyPr rot`: how far the text is turned, in 60000ths of a degree clockwise.
    pub turn: Option<i32>,
    /// `c15:showDataLabelsRange`: the text of the cell in [`ChartSeries::label_cells`].
    pub cells: bool,
    /// `showLegendKey`: the series' key of the legend beside the text.
    pub legend_key: bool,
    /// `showBubbleSize`.
    pub bubble_size: bool,
    /// The text in `source` has fields, each one character ([`label_field_mark`]), so that no written text is taken for one.
    pub fields: bool,
    /// `txPr/a:p/a:pPr algn`: `l`, `ctr`, `r`, `just` or `dist`.
    pub align: Option<String>,
    /// `txPr/a:p/a:pPr rtl`.
    pub right_to_left: Option<bool>,
}

/// The fields that the text of a label can have, as the file names them (`a:fld type`).
pub const LABEL_FIELDS: [&str; 8] = ["CELLRANGE", "SERIESNAME", "CATEGORYNAME", "VALUE", "XVALUE", "YVALUE", "BUBBLESIZE", "PERCENTAGE"];

/// The character that stands for a field in the text of a label: one that no text has (the first of them is U+FDD0).
pub fn label_field_mark(name: &str) -> Option<char> {
    let at = LABEL_FIELDS.iter().position(|field| *field == name)?;
    char::from_u32(0xFDD0 + at as u32)
}

/// The field that a character of a label's text stands for.
pub fn label_field_of(mark: char) -> Option<&'static str> {
    LABEL_FIELDS.get((mark as usize).checked_sub(0xFDD0)?).copied()
}

/// A label's text with what its fields show. One that the chart has nothing for shows its name in brackets, as Excel
/// does (16.0.20729).
pub fn label_with_fields(text: &str, shown: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match label_field_of(letter) {
            Some(name) => out += &shown(name).unwrap_or_else(|| format!("[{name}]")),
            None => out.push(letter),
        }
    }
    out
}

impl ChartLabels {
    /// Whether there is anything to show.
    pub fn shows(&self) -> bool {
        !self.deleted && (self.value || self.category || self.series || self.percent || self.cells || self.bubble_size || self.legend_key)
    }

    /// What stands between two parts: the separator said, else a new line between the name and the share of a slice,
    /// and a comma between any others (Excel 16.0.20729).
    pub fn between(&self) -> &str {
        let slice = self.category && self.percent && !self.value && !self.series;
        self.separator.as_deref().unwrap_or(if slice { "\n" } else { ", " })
    }
}

/// One `c:errBars` of a series (dc-zjsg.6), as the file states it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ChartErrorBars {
    /// `errDir`: `x` or `y` (`None`: the value direction).
    pub direction: Option<String>,
    /// `errBarType`: `both`, `plus` or `minus`.
    pub kind: Option<String>,
    /// `errValType`: `fixedVal`, `percentage`, `stdDev`, `stdErr` or `cust`.
    pub value_type: Option<String>,
    /// `val`: the amount, percent or number of standard deviations.
    pub value: Option<String>,
    /// Drawn with end caps (`noEndCap` absent or 0).
    pub end_cap: bool,
    /// `plus` and `minus`: a custom amount's values (`errValType` `cust`), one per point, as a reference with the
    /// points Excel cached, or a literal.
    pub plus: Option<ChartData>,
    pub minus: Option<ChartData>,
    /// The bars' own `c:spPr`, for drawing.
    pub paint: ChartPaint,
}

impl Default for ChartErrorBars {
    fn default() -> Self {
        ChartErrorBars { direction: None, kind: None, value_type: None, value: None, end_cap: true, plus: None, minus: None, paint: ChartPaint::default() }
    }
}

/// How a series' points are marked (`c:marker`), for drawing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChartMarker {
    /// `c:symbol`: `none`, `circle`, `square`, ...; `None` for the automatic one.
    pub symbol: Option<String>,
    /// `c:size`, in points.
    pub size: Option<u32>,
    pub paint: ChartPaint,
}

/// A fill and an outline as the file states them, for drawing. A color is `RRGGBB`, or a scheme color's name with its
/// modifiers (`tx1+lumMod=15000+lumOff=85000`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChartPaint {
    pub fill: Option<String>,
    /// `a:alpha` of the fill's color, in 100000ths: how opaque it is.
    pub alpha: Option<u32>,
    /// `a:gradFill` or `a:pattFill`; `fill` is then its first color.
    pub gradient: Option<ChartGradient>,
    /// `a:noFill`: what lies behind shows through.
    pub no_fill: bool,
    pub line: Option<String>,
    /// `a:ln` carries `a:noFill`.
    pub no_line: bool,
    /// `a:ln w`, in EMU.
    pub width: Option<u32>,
    /// `a:prstDash val`.
    pub dash: Option<String>,
    /// `a:effectLst`'s `a:outerShdw`.
    pub shadow: Option<crate::ShapeShadow>,
}

/// Where someone put an element of a chart (`c:manualLayout`). The numbers stay as the file writes them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChartPlace {
    /// The place is that of the plot itself (`c:layoutTarget inner`), without the labels of its axes.
    pub inner: bool,
    /// The left edge in parts of the chart's width, from the chart's edge, or from the automatic place where it says so.
    pub x: Option<ChartEdge>,
    /// The same from the top, in parts of the chart's height.
    pub y: Option<ChartEdge>,
    /// The width and the height in parts of the chart's.
    pub width: Option<String>,
    pub height: Option<String>,
}

/// An edge of a [`ChartPlace`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChartEdge {
    pub at: String,
    /// It counts from the automatic place.
    pub shifted: bool,
}

/// A fill that runs from color to color.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChartGradient {
    /// Each `a:gs`: its `pos` in 100000ths and its color as in [`ChartPaint::fill`].
    pub stops: Vec<(u32, Option<String>)>,
    /// `a:lin ang`, in 60000ths of a degree clockwise.
    pub angle: Option<i32>,
    /// `a:path`: the colors run from the middle outward, or from `focus`.
    pub path: bool,
    /// `a:fillToRect` `l`, `t`, `r`, `b` of a path in 100000ths; `None` for the middle.
    pub focus: Option<[u32; 4]>,
    /// `a:pattFill`: no gradient but a pattern of this preset, whose lines have the first color and whose ground the second.
    pub pattern: Option<String>,
}

/// A point with a look of its own whose number changed as rows or columns of its series were hidden or shown: the numbers
/// of `c:dPt` and `c:dLbl` count only the points that show (Excel 16.0.20625, 25 December 2026).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct MovedPoint {
    /// Its number in the file; `None` for one that the file has no look of.
    pub stored: Option<u32>,
    /// Its place among all cells of the series.
    pub place: u32,
    /// Its number now; `None` while it is hidden, and its look then waits here.
    pub shown: Option<u32>,
    pub paint: Option<ChartPaint>,
    pub exploded: Option<u32>,
    pub marker: Option<ChartMarker>,
    pub label: Option<Box<ChartLabels>>,
}

/// One `c:ser`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChartSeries {
    /// The series' `c:spPr`, for drawing.
    pub paint: ChartPaint,
    /// `c:marker`; `None` where the series states none.
    pub marker: Option<ChartMarker>,
    /// `c:smooth`.
    pub smooth: bool,
    /// `c:invertIfNegative`: a negative column or bar is filled in another color.
    pub invert: bool,
    /// That color (`c14:invertSolidFillFmt`); `None` is white with a black edge.
    pub invert_color: Option<String>,
    /// The points painted by themselves (`c:dPt`), by index.
    pub points: Vec<(u32, ChartPaint)>,
    /// The points marked in a way of their own (`c:dPt/c:marker`), by index.
    pub point_markers: Vec<(u32, ChartMarker)>,
    /// `c:explosion` of a pie's or doughnut's series (`None`) and of its points, in percent of the radius.
    pub exploded: Vec<(Option<u32>, u32)>,
    /// The points that hidden rows or columns gave another number since the file was read.
    pub moved_points: Vec<MovedPoint>,
    /// `c:idx`: the series' place in the chart's colours.
    pub index: u32,
    /// `c:order` as the file gives it: the series' place among the chart's series, whichever plot draws it. `None` is
    /// the place its number gives.
    pub order: Option<u32>,
    /// A simple series-wide value-label setting; complex labels remain unmodelled.
    pub show_values: Option<bool>,
    /// The labels explicitly use the source cells' number formats.
    pub value_labels_source_linked: bool,
    pub name: Option<ChartData>,
    /// `c:cat`, or a scatter series' `c:xVal`.
    pub categories: Option<ChartData>,
    /// `c:val`, or a scatter series' `c:yVal`.
    pub values: Option<ChartData>,
    /// An Excel 2016 hierarchy chart's category levels above the leaves (`cx:strDim`'s later `cx:lvl`), nearest the
    /// leaves first; a parent's name is given at its first point and holds until the next (dc-zjsg.6).
    pub outer_levels: Vec<Vec<Option<String>>>,
    /// A bubble series' `c:bubbleSize` (dc-zjsg.6).
    pub bubble_sizes: Option<ChartData>,
    /// The series' `c:trendline`s (dc-zjsg.6).
    pub trendlines: Vec<ChartTrendline>,
    /// The series' `c:errBars` (dc-zjsg.6).
    pub error_bars: Vec<ChartErrorBars>,
    /// What the series' `c:dLbls` shows, for drawing (dc-zjsg.6).
    pub labels: Option<ChartLabels>,
    /// The cells whose texts the labels can show (`c15:datalabelsRange`).
    pub label_cells: Option<ChartData>,
    /// The series' fill (`c:spPr/a:solidFill`): `RRGGBB` (`a:srgbClr`) or a scheme colour's name
    /// (`a:schemeClr`, e.g. `accent2`) with the modifiers it holds (`accent2+lumMod=60000`).
    pub fill: Option<String>,
    /// The series' own outline (`c:spPr/a:ln`): a bar's border, a line's line (dc-oxh8w.67).
    pub line: ChartBorder,
    /// The counter of the series' `c16:uniqueId` in a chart this session made (dc-piw0.10 Q17): it
    /// only goes up, a deleted series' number is not reused, `SetSourceData` keeps the numbers of the
    /// series it reuses. `None` writes the series' `idx + 2`.
    pub unique_id: Option<u32>,
    /// Chart filter flag (`Series.IsFiltered`, dc-oxh8w.3), including imported filtered series.
    pub filtered: bool,
}

/// One plot of a chart's plot area (`c:barChart`, `c:lineChart`, ...).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChartPlot {
    /// The element's name: `barChart`, `bar3DChart`, `lineChart`, `areaChart`, `pieChart`,
    /// `doughnutChart`, `scatterChart`, `radarChart`, `bubbleChart`, ...
    pub kind: String,
    /// A bar plot's `c:barDir`: `col` or `bar`.
    pub bar_direction: Option<String>,
    /// `c:grouping`: `clustered`, `stacked`, `percentStacked` or `standard`.
    pub grouping: Option<String>,
    /// `c:varyColors`: each point its own colour (a pie's slices).
    pub vary_colors: bool,
    /// A simple plot-wide value-label setting; complex labels remain unmodelled.
    pub show_values: Option<bool>,
    /// The labels explicitly use the source cells' number formats.
    pub value_labels_source_linked: bool,
    pub series: Vec<ChartSeries>,
    /// A line plot's `c:marker`: series that state no marker have an automatic one.
    pub markers: bool,
    /// The axes this plot actually references, in stored order.
    pub axis_ids: Vec<u32>,
    /// A radar plot's `c:radarStyle` (`standard`, `marker`, `filled`) (dc-zjsg.6).
    pub style: Option<String>,
    /// A bubble plot's `c:bubbleScale` (percent, 100 when absent) and `c:sizeRepresents` (`area` or `w`).
    pub bubble_scale: Option<u32>,
    /// A bar plot's `c:gapWidth` and `c:overlap`, in hundredths of a bar's width, for drawing: 150 and 0 where the
    /// file states none. Zero for other plots.
    pub bar_gap: u32,
    pub bar_overlap: i32,
    pub bubble_width: bool,
    /// A stock or line plot's `c:hiLowLines` and a stock plot's `c:upDownBars` (dc-zjsg.6).
    pub high_low_lines: bool,
    /// The outline of the high-low lines as the file states it.
    pub high_low_paint: ChartPaint,
    /// A line or area plot's `c:dropLines` (dc-zjsg.6).
    pub drop_lines: bool,
    /// The outline of the drop lines as the file states it.
    pub drop_paint: ChartPaint,
    /// The outline of `c:serLines`, which the settings say are there.
    pub series_lines_paint: ChartPaint,
    /// `c:upBars` and `c:downBars`, as the file paints them.
    pub up_paint: ChartPaint,
    pub down_paint: ChartPaint,
    /// What the plot's `c:dLbls` shows, for drawing (dc-zjsg.6).
    pub labels: Option<ChartLabels>,
    /// An Excel 2016 waterfall's subtotal points (`cx:subtotals`), by index (dc-zjsg.6).
    pub subtotals: Vec<u32>,
    /// An Excel 2016 box and whisker's `cx:statistics quartileMethod="inclusive"` and `cx:visibility` (`meanMarker`,
    /// `meanLine`, `outliers`, `nonoutliers`) as the file states them (dc-zjsg.6).
    pub box_inclusive: bool,
    pub box_visibility: Option<[bool; 4]>,
    /// An Excel 2016 histogram's `cx:binning` (dc-zjsg.6); `None` for the automatic one.
    pub binning: Option<Binning>,
    /// A Pareto: the histogram's series is followed by a `paretoLine` series (the cumulative percentage).
    pub pareto: bool,
    /// An Excel 2016 chart's `cx:catScaling gapWidth` (as a share of a bar), as written; `None` when absent.
    pub gap_width: Option<String>,
    /// A doughnut's `c:holeSize` in percent of its width: zero, no hole, where the file states none.
    pub hole: u8,
    /// A pie's or doughnut's `c:firstSliceAng`: where its first slice starts, in degrees clockwise from the top.
    pub first_slice: u16,
    /// A surface plot's `c:wireframe` (dc-zjsg.6).
    pub wireframe: bool,
    pub up_down_bars: bool,
    /// Settings that nothing here is drawn by, as the file writes them, by the element's name: `splitType`, `splitPos`,
    /// `secondPieSize`, `serLines`, `showNegBubbles`, `gapDepth`, `shape`. One that this kind of plot has no element for
    /// lasts until the workbook is closed, as in Excel.
    pub settings: std::collections::BTreeMap<String, String>,
}

/// A histogram's `cx:binning` as the file states it: the numbers as written (the model is hashed, so no floats).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Binning {
    /// `cx:binSize val`: the width of a bin.
    pub size: Option<String>,
    /// `cx:binCount val`: the number of bins.
    pub count: Option<String>,
    /// `intervalClosed="l"`: bins closed on the left (the default is closed on the right).
    pub closed_left: bool,
    /// `cx:underflow val` / `cx:overflow val`: the value at or below (above) which values fall in one bin.
    pub underflow: Option<String>,
    pub overflow: Option<String>,
}

/// The outline of a chart area or plot area: what a file states, `None` where it states nothing (dc-oxh8w.61).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChartBorder {
    /// `a:ln` carries `a:noFill`: no outline is drawn.
    pub none: bool,
    /// Six-digit RGB of the outline's `a:solidFill`.
    pub color: Option<String>,
    /// `a:prstDash val`.
    pub dash: Option<String>,
    /// `a:ln w`, in EMU.
    pub width: Option<u32>,
}

/// A shape in a chart. Its place goes with the size of the chart: millionths of the chart's width and height.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ChartShape {
    /// The upper left corner.
    pub from: (i64, i64),
    pub to: ChartShapeEnd,
    pub shape: crate::Shape,
    /// The shape was made since the file was opened.
    pub made: bool,
}

/// How far a [`ChartShape`] goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChartShapeEnd {
    /// The lower right corner (`cdr:relSizeAnchor`), in millionths of the chart.
    Corner(i64, i64),
    /// A width and height that the chart's size does not change (`cdr:absSizeAnchor`), in EMU.
    Size(i64, i64),
}

/// One chart on a sheet.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Chart {
    /// What the chart looks like where nothing is stated.
    pub looks: ChartLooks,
    /// The anchor's `editAs` (`oneCell`, `absolute`; `None` for the default `twoCell`): how the frame follows the cells
    /// when rows or columns are resized or hidden.
    pub edit_as: Option<String>,
    /// The chart part.
    pub part: String,
    /// The frame's name (`xdr:cNvPr name`, e.g. `Chart 1`).
    pub name: String,
    /// The alternative text of the frame, `xdr:cNvPr descr`.
    pub description: Option<String>,
    /// Whether the frame's `xdr:cNvPr` carries `hidden="1"` (`ChartObject.Visible = False`, dc-oxh8w.3).
    pub hidden: bool,
    /// The anchor's `xdr:clientData fPrintsWithSheet` (true when absent): printed with the sheet.
    pub prints: bool,
    /// `fLocksWithSheet` beside it (true when absent): the sheet's protection covers the chart.
    pub locked: bool,
    pub anchor: ChartAnchor,
    /// The shape identity (`xdr:cNvPr id`) a chart this session made is written with: Excel's
    /// default name `Chart N` is its id less one, and the sheet's charts and shapes share one
    /// counter. `None` for a chart read from a file and for charts the user interface made.
    pub drawing_id: Option<u32>,
    /// The chart was made since the file was opened: its anchor and its references are those of the sheet as it is now
    /// (a row or column edit moves them in the model), while a chart of the file keeps what the file states.
    pub made: bool,
    /// How many of the row and column edits since the file was opened the references of a chart of the file have taken in.
    /// None where they are the file's own. Its anchor is always the file's.
    pub followed_edits: usize,
    /// The part of the chart of the file this one was copied from. The save writes the copy from that part, so it keeps
    /// what the model does not hold.
    pub copy_of: Option<String>,
    /// The language (`a:rPr lang`) of the title run a chart this session made writes (Excel: the
    /// install/regional language, dc-piw0.10 Q15); `None` writes `en-US`.
    pub lang: Option<String>,
    /// The next `c16:uniqueId` counter a series of a chart this session made takes.
    pub unique_next: u32,
    /// The title's text, as written in the chart (`c:rich`), or its formula's cached text.
    pub title: Option<String>,
    /// The title's formula, when it reads a cell.
    pub title_formula: Option<String>,
    /// `c:autoTitleDeleted`: Excel shows no title when the chart writes none.
    pub auto_title_deleted: bool,
    /// `c:plotVisOnly`: exclude hidden source cells from chart series.
    pub plot_visible_only: bool,
    /// The legend's position (`c:legendPos`: `r`, `l`, `t`, `b`, `tr`), `None` without a legend.
    pub legend: Option<String>,
    pub plots: Vec<ChartPlot>,
    pub axes: Vec<ChartAxis>,
    pub text_style: ChartTextStyle,
    /// The chart area's fill (`c:chartSpace/c:spPr`), six-digit RGB; `None` is the chart's own (dc-oxh8w.31).
    pub area_fill: Option<String>,
    /// The chart area's and the plot area's `c:spPr`, for drawing.
    pub area_paint: ChartPaint,
    pub plot_paint: ChartPaint,
    /// `c:dTable`: the table of the series' values under the plot.
    pub data_table: Option<ChartDataTable>,
    /// The plot area's fill (`c:plotArea/c:spPr`), six-digit RGB; `None` is the chart's own.
    pub plot_fill: Option<String>,
    /// The chart area's outline (`c:chartSpace/c:spPr/a:ln`); all `None` is the chart's own (dc-oxh8w.61).
    pub area_border: ChartBorder,
    /// The plot area's outline (`c:plotArea/c:spPr/a:ln`).
    pub plot_border: ChartBorder,
    /// Multiple rich runs or paragraphs need a text-range editing model.
    pub element_text_complex: std::collections::BTreeSet<String>,
    /// `legend-entry:` with a number is an entry of the legend, which says only what differs from the legend.
    pub element_text: std::collections::BTreeMap<String, ChartTextStyle>,
    /// The fill and the outline of the titles and of the legend (`c:spPr`), by the keys of `element_text`.
    pub element_paint: std::collections::BTreeMap<String, ChartPaint>,
    /// How far the text of the titles and of the axes' labels is turned (`a:bodyPr rot`, 60000ths of a degree clockwise),
    /// by the same keys. An axis whose labels turn by themselves states none.
    pub element_turn: std::collections::BTreeMap<String, i32>,
    /// Where someone put an element, by the names of [`Self::element_text`] and `plot` for the plot area
    /// (`c:manualLayout`). One that is not here stands in its automatic place.
    pub element_place: std::collections::BTreeMap<String, ChartPlace>,
    /// The entries that the legend leaves out (`c:legendEntry` with `c:delete`), by their number.
    pub legend_hidden: std::collections::BTreeSet<u32>,
    /// The shapes and pictures that lie in the chart (`c:userShapes`), from the back to the front.
    pub shapes: Vec<ChartShape>,
    /// The formulas of the chart's part that no other field holds, in the part's order: the cell an axis title shows,
    /// the range data labels are taken from, the whole range behind a filtered one. Nothing here reads them; they are
    /// held so that every edit that moves references moves these too.
    pub kept_formulas: Vec<String>,
    /// Settings that nothing here is drawn by, as the file writes them, by where they stand: `view3D/rotX`,
    /// `protection/data`, `showDLblsOverMax`.
    pub settings: std::collections::BTreeMap<String, String>,
}

impl ChartSeries {
    /// Everything of the series that a formula can stand in: name, categories, values, bubble sizes, the amounts of
    /// its error bars and the cells its labels show.
    pub fn sources(&self) -> impl Iterator<Item = &ChartData> {
        let bars = self.error_bars.iter().flat_map(|bars| [&bars.plus, &bars.minus]);
        let labels = self.labels.iter().flat_map(|labels| &labels.points).map(|(_, point)| &point.source);
        [&self.name, &self.categories, &self.values, &self.bubble_sizes].into_iter().chain(bars).chain(labels).chain([&self.label_cells]).flatten()
    }

    /// [`ChartSeries::sources`], to change.
    pub fn sources_mut(&mut self) -> impl Iterator<Item = &mut ChartData> {
        let bars = self.error_bars.iter_mut().flat_map(|bars| [&mut bars.plus, &mut bars.minus]);
        let labels = self.labels.iter_mut().flat_map(|labels| &mut labels.points).map(|(_, point)| &mut point.source);
        [&mut self.name, &mut self.categories, &mut self.values, &mut self.bubble_sizes]
            .into_iter().chain(bars).chain(labels).chain([&mut self.label_cells]).flatten()
    }
}

impl Chart {
    /// Every formula of the chart: those of its title and its axes' titles, those of its series, and those only its part holds.
    pub fn formulas(&self) -> impl Iterator<Item = &String> {
        let series = self.plots.iter().flat_map(|plot| &plot.series).flat_map(ChartSeries::sources);
        let axes = self.axes.iter().filter_map(|axis| axis.title_formula.as_ref());
        self.title_formula.iter().chain(axes).chain(series.filter_map(|data| data.formula.as_ref())).chain(&self.kept_formulas)
    }

    /// [`Chart::formulas`], to change.
    pub fn formulas_mut(&mut self) -> impl Iterator<Item = &mut String> {
        let series = self.plots.iter_mut().flat_map(|plot| &mut plot.series).flat_map(ChartSeries::sources_mut);
        let axes = self.axes.iter_mut().filter_map(|axis| axis.title_formula.as_mut());
        self.title_formula.iter_mut().chain(axes).chain(series.filter_map(|data| data.formula.as_mut())).chain(&mut self.kept_formulas)
    }

    /// The series as Excel numbers them, whichever plot draws them: for each number the place of the series counted over
    /// the plots.
    pub fn series_order(&self) -> Vec<usize> {
        let mut places: Vec<_> = self.plots.iter().flat_map(|plot| &plot.series).enumerate()
            .map(|(place, series)| (series.order.unwrap_or(series.index), place)).collect();
        places.sort_unstable();
        places.into_iter().map(|(_, place)| place).collect()
    }

    /// Moves a series among those of its plot. The plot keeps its numbers in the chart ([`Chart::series_order`]) and
    /// gives them out anew; a series keeps its index, and with it its colour.
    pub fn move_series(&mut self, plot: usize, from: usize, to: usize) {
        let series = &mut self.plots[plot].series;
        let mut numbers: Vec<_> = series.iter().map(|series| series.order.unwrap_or(series.index)).collect();
        numbers.sort_unstable();
        let moved = series.remove(from);
        series.insert(to.min(series.len()), moved);
        for (series, number) in series.iter_mut().zip(numbers) {
            series.order = Some(number).filter(|number| *number != series.index);
        }
    }

    /// Whether Excel writes the title's text itself.
    pub fn automatic_title(&self) -> bool {
        self.looks.titled && !self.auto_title_deleted && self.title.is_none() && self.title_formula.is_none()
    }

    /// The series whose name an automatic title shows: the only one, or the first of a pie with a title. `None` where
    /// the title is "Chart Title", or there is none (Excel 16.0.20625, dc-zjsg.6).
    pub fn title_series(&self) -> Option<&ChartSeries> {
        if self.auto_title_deleted || self.title.is_some() || self.title_formula.is_some() {
            return None;
        }
        let mut shown = self.plots.iter().flat_map(|plot| &plot.series).filter(|series| !series.filtered);
        let first = shown.next()?;
        let pie = self.looks.titled && self.plots.iter().all(|plot| matches!(plot.kind.as_str(), "pieChart" | "pie3DChart" | "ofPieChart"));
        ((pie || shown.next().is_none()) && (first.name.is_some() || !self.looks.titled)).then_some(first)
    }
}

/// How the parts of a chart look that state nothing about it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChartLooks {
    /// `c:roundedCorners`: the chart area's corners are round.
    pub rounded: bool,
    /// The file is of Excel 2007, whose charts have other defaults for what is left out.
    pub older: bool,
    /// `c:overlay` of the title and of the legend: it lies over the plot, which leaves it no room.
    pub title_over: bool,
    pub legend_over: bool,
    /// The title is bold unless its text says otherwise: its paragraph has default run properties (`a:defRPr`), without
    /// which Excel's title is not (docs/research/charts-2026-12-23, chart-rings.xlsx).
    pub title_bold: bool,
    /// The chart has a `c:title`. Without text of its own it is an automatic title: Excel shows the name of the only
    /// series, or of a pie's first, else "Chart Title".
    pub titled: bool,
    /// `c:dispBlanksAs`.
    pub blanks: ChartBlanks,
    /// The chart style, as `Chart.ChartStyle` counts it: 1 to 48 (`c:style`), or the number of the style part of the
    /// newer ones, from 201. 0 where the chart says none.
    pub style: u16,
    /// The number of its color part (`Chart.ChartColor`), 0 without one.
    pub colors: u8,
    /// `c16r3:dispNaAsBlank`: a cell with #N/A is drawn as an empty one.
    pub na_as_blank: bool,
}

/// What a line does at an empty cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ChartBlanks {
    /// It breaks off.
    #[default]
    Gap,
    /// It goes down to zero.
    Zero,
    /// It goes straight on to the next point.
    Span,
}

/// A sheet's charts and how many the reading left out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct SheetCharts {
    pub charts: Vec<Chart>,
    pub unread: usize,
}

/// Retained linear-axis settings. Numeric source text is preserved until explicitly edited.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChartAxis {
    pub id: u32,
    pub cross_axis: Option<u32>,
    pub kind: String,
    pub position: Option<String>,
    /// The package retains the axis for layout but marks it absent with `c:delete`.
    pub deleted: bool,
    /// `c:majorGridlines` and `c:minorGridlines`: `None` where the axis has none.
    pub major_gridlines: Option<ChartPaint>,
    pub minor_gridlines: Option<ChartPaint>,
    /// `c:minorUnit`, as written.
    pub minor_unit: Option<String>,
    /// `c:auto`: whether the axis counts dates follows from the format of its cells.
    pub auto: bool,
    /// `c:baseTimeUnit` of a date axis: `days`, `months` or `years`.
    pub base_unit: Option<String>,
    /// The axis' `c:spPr`, for drawing.
    pub paint: ChartPaint,
    /// `c:majorTickMark` (`out`, `in`, `cross` or `none`), as written.
    pub major_tick: Option<String>,
    /// `c:minorTickMark`, likewise.
    pub minor_tick: Option<String>,
    /// `c:tickLblPos` `low` or `high`: the labels stand at that end of the other axis; `None` is beside the axis itself.
    pub labels_at: Option<String>,
    /// Whether the file explicitly hides the axis tick labels.
    pub tick_labels_hidden: bool,
    /// Whether the file explicitly suppresses the axis line.
    pub line_hidden: bool,
    /// Explicit RGB for the axis line, when its line is supported.
    pub line_color: Option<String>,
    /// Explicit axis label number format, when it is independent of source cells.
    pub number_format: Option<String>,
    /// Explicit RGB for the major gridlines, when their line is supported.
    pub major_gridline_color: Option<String>,
    /// The text of the title, when available; of a title that shows a cell, what the file last saw there.
    pub title: Option<String>,
    /// The cell the title shows.
    pub title_formula: Option<String>,
    pub minimum: Option<String>,
    pub maximum: Option<String>,
    pub major_unit: Option<String>,
    pub reversed: bool,
    pub log_base: Option<String>,
    pub cross_between: Option<String>,
    /// `c:crosses`: where this axis stands on the one it crosses (`min` or `max`); `None` is at its zero (`autoZero`).
    pub crosses: Option<String>,
    /// `c:crossesAt`: the value of the other axis, or the number of its category, where this axis stands.
    pub crosses_at: Option<String>,
    /// `c:tickLblSkip` and `c:tickMarkSkip` of a category axis: one label, and one tick mark, for so many categories.
    pub label_skip: Option<u32>,
    pub mark_skip: Option<u32>,
    /// `c:majorTimeUnit` and `c:minorTimeUnit` of a date axis: `days`, `months` or `years`.
    pub major_time_unit: Option<String>,
    pub minor_time_unit: Option<String>,
    /// `c:dispUnits`: the labels count in these, a name (`thousands`) or a number of the file's `c:custUnit`.
    pub display_unit: Option<String>,
    /// `c:dispUnitsLbl`: the axis says in what its labels count.
    pub display_unit_label: bool,
    /// Settings that nothing here is drawn by, as the file writes them, by the element's name: `lblAlgn`, `lblOffset`,
    /// `noMultiLvlLbl`.
    pub settings: std::collections::BTreeMap<String, String>,
}

impl ChartAxis {
    /// The axes that Excel gives a new chart of 2016 of this `kind` (Excel 16.0.20625, dc-zjsg.6): names below and values
    /// with gridlines at the left. A funnel has the axis of its names alone, a Pareto the percentages at the right too,
    /// and tiles and rings have none.
    pub fn of_2016(kind: &str, pareto: bool) -> Vec<Self> {
        let funnel = kind == "cx:funnel";
        if !kind.starts_with("cx:") || matches!(kind, "cx:treemap" | "cx:sunburst" | "cx:regionMap") {
            return Vec::new();
        }
        let mut axes = vec![Self {
            id: u32::from(funnel),
            cross_axis: (!funnel).then_some(1),
            kind: "catAx".into(),
            position: Some(if funnel { "l" } else { "b" }.into()),
            ..Self::default()
        }];
        if !funnel {
            axes.push(Self {
                id: 1,
                cross_axis: Some(0),
                kind: "valAx".into(),
                position: Some("l".into()),
                major_gridlines: Some(ChartPaint::default()),
                ..Self::default()
            });
        }
        if pareto {
            axes.push(Self {
                id: 2,
                cross_axis: Some(0),
                kind: "valAx".into(),
                position: Some("r".into()),
                minimum: Some("0".into()),
                maximum: Some("1".into()),
                ..Self::default()
            });
        }
        axes
    }
}

/// The table under a plot: a column for each category, and a row for each series.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChartDataTable {
    /// `c:showHorzBorder`, `c:showVertBorder` and `c:showOutline`: which of its lines are drawn.
    pub horizontal: bool,
    pub vertical: bool,
    pub outline: bool,
    /// `c:showKeys`: each row begins with the legend key of its series.
    pub keys: bool,
    /// The look of its lines, and of its text.
    pub paint: ChartPaint,
    pub text: ChartTextStyle,
}

impl ChartDataTable {
    /// Whether these plots can have one: columns, bars, lines, areas and stock prices do; pies, scatters, bubbles,
    /// radars and the charts of 2016 do not.
    pub fn offered(plots: &[ChartPlot]) -> bool {
        plots.iter().all(|plot| {
            matches!(
                plot.kind.as_str(),
                "barChart" | "lineChart" | "areaChart" | "stockChart" | "bar3DChart" | "line3DChart" | "area3DChart"
            )
        })
    }
}

/// Known chart text properties; unrelated DrawingML remains in source.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ChartTextStyle {
    pub family: Option<String>,
    /// Hundredths of a point, as DrawingML stores `sz`.
    pub size: Option<u32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    /// RGB or a stored theme colour name.
    pub color: Option<String>,
}
