//! A sheet's charts as a skin draws them (dc-6yw): each chart's place on the sheet, title, legend
//! and plots, and each series' name, categories (a scatter's X values) and values as the workbook
//! holds them now. A series' formulas are evaluated by the one evaluator
//! (through [`calc_engine::DetachedFormula`]), so a chart follows
//! every edit and recalculation; a series whose formula does not evaluate shows the points the
//! file cached with it, and says so ([`SeriesView::cached`]).
//!
//! As Excel reads a series' cells (measured through `Chart.SeriesCollection(i).Values` and
//! `.XValues`: tests/fixtures/dc_6yw/charts-excel.txt): a number is plotted; anything else is a
//! gap (`None`). A series' colour is its `c:spPr` fill, else the theme's accent colour for its
//! index (accent1 to accent6 in turn); a plot that varies its colours by point (a pie) takes them
//! by point in the same order.
//!
//! Linear and logarithmic value axes are retained, editable and drawn, including column/line
//! combinations with primary or secondary pairs. Stacked logarithmic plots are preserved
//! with a drawing notice. Not modelled: 3-D, chart number
//! formats, trendlines, error bars, data labels, and the darker and
//! lighter accents Excel uses past the sixth series.

use calc_value::SameBits as _;
use crate::state::HostState;
use calc_doc::{ChartAnchor, ChartData, DrawingPoint};
pub use calc_doc_model::{ChartEdge, ChartTextStyle};
use calc_doc_model::{AxisLayouts, ChartSeries};
use calc_doc_model::value::{CalcValue, CellKey, CoreRef, SheetId};

/// The picture formats of `Chart.Export`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    /// Portable Network Graphics.
    Png,
    /// Graphics Interchange Format.
    Gif,
    /// JPEG.
    Jpg,
}

/// Draws a chart to the bytes of a picture, `width` by `height` pixels. calc-host cannot depend on the
/// drawing (it is built on [`ChartView`]), so the application installs it ([`set_chart_exporter`]);
/// calc-chart-render's `install` is the one implementation.
pub type ChartExporter = fn(&ChartView, u32, u32, ExportFormat) -> Result<Vec<u8>, String>;

static EXPORTER: std::sync::OnceLock<ChartExporter> = std::sync::OnceLock::new();

/// Install the chart rasteriser; the first installation stays.
pub fn set_chart_exporter(exporter: ChartExporter) {
    let _ = EXPORTER.set(exporter);
}

/// The installed chart rasteriser, if any.
pub fn chart_exporter() -> Option<ChartExporter> {
    EXPORTER.get().copied()
}

/// Where the parts of a chart of this size in pixels stand: left, top, width and height by the names of
/// [`ChartView::element_place`], with `plot` for the plot area and `plot-inside` for it without the labels of its axes.
/// Installed by the same crate as [`ChartExporter`].
/// With `true` it says instead where the marks and the labels of the points stand (`mark:SERIES:POINT`,
/// `label:SERIES:POINT`, the series in the order of the plots).
pub type ChartMeasurer = fn(&ChartView, f64, f64, bool) -> std::collections::BTreeMap<String, [f64; 4]>;

static MEASURER: std::sync::OnceLock<ChartMeasurer> = std::sync::OnceLock::new();

pub fn set_chart_measurer(measurer: ChartMeasurer) {
    let _ = MEASURER.set(measurer);
}

pub fn chart_measurer() -> Option<ChartMeasurer> {
    MEASURER.get().copied()
}

/// EMU to a pixel at 96 dots per inch.
pub const EMU_PER_PIXEL: f64 = 9_525.0;

/// A corner of a chart: a cell, and the offset into it in pixels at 100%.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChartCorner {
    /// Worksheet cell containing the anchor point.
    pub cell: CellKey,
    /// Horizontal offset from the cell origin in pixels at 100% zoom.
    pub dx: f64,
    /// Vertical offset from the cell origin in pixels at 100% zoom.
    pub dy: f64,
}

/// Where a chart is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChartPlace {
    /// Between two corners: it moves and sizes with the cells under them.
    Cells {
        /// Top-left anchor.
        from: ChartCorner,
        /// Bottom-right anchor.
        to: ChartCorner,
    },
    /// From a corner, with a size in pixels at 100%.
    Sized {
        /// Top-left anchor.
        from: ChartCorner,
        /// Fixed width in pixels at 100% zoom.
        width: f64,
        /// Fixed height in pixels at 100% zoom.
        height: f64,
    },
    /// At a position on the sheet, in pixels at 100%.
    Absolute {
        /// Horizontal position from the sheet origin.
        x: f64,
        /// Vertical position from the sheet origin.
        y: f64,
        /// Fixed width.
        width: f64,
        /// Fixed height.
        height: f64,
    },
}

/// What a plot draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChartKind {
    /// Vertical bars (`barDir="col"`).
    Column,
    /// Horizontal bars.
    Bar,
    /// Points joined by lines across categories.
    Line,
    /// Filled regions beneath series lines across categories.
    Area,
    /// Slices of a circle sized by value.
    Pie,
    /// Slices of a ring sized by value.
    Doughnut,
    /// Points positioned by numeric X and Y coordinates.
    Scatter,
    /// `radarChart` (dc-zjsg.6).
    Radar,
    /// `bubbleChart`: a scatter whose points are sized (dc-zjsg.6).
    Bubble,
    /// `stockChart`: high-low lines with open and close marks over categories (dc-zjsg.6).
    Stock,
    /// An Excel 2016 waterfall (`cx:waterfall`): each point a step from the running total, subtotals from zero.
    Waterfall,
    /// An Excel 2016 funnel (`cx:funnel`): centred bars as wide as their values.
    Funnel,
    /// An Excel 2016 box and whisker (`cx:boxWhisker`): each category's values as quartiles, whiskers and outliers.
    BoxWhisker,
    /// An Excel 2016 histogram (`cx:clusteredColumn`): the values counted into bins; a Pareto adds the cumulative line.
    Histogram,
    /// A surface (`surface3DChart`, or a top-down `surfaceChart` contour): the series as rows of a grid, the values heights.
    Surface,
    /// An Excel 2016 treemap (`cx:treemap`): nested rectangles sized by value.
    Treemap,
    /// An Excel 2016 sunburst (`cx:sunburst`): rings of arcs sized by value, one ring a level.
    Sunburst,
    /// Another kind, by its element name (`surfaceChart`, `ofPieChart`, ...).
    Other(String),
}

pub use calc_doc_model::{ChartAxis, ChartDataTable, ChartPaint, ChartShape, ChartShapeEnd};

/// A fill and an outline as they are drawn, colors resolved to `RRGGBB`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PaintView {
    /// The color the file states.
    pub fill: Option<String>,
    /// The fill runs from color to color.
    pub gradient: Option<GradientView>,
    /// How opaque the fill is, from 0 to 1; `None` is entirely.
    pub opacity: Option<f64>,
    /// Nothing is filled: what lies behind shows through.
    pub no_fill: bool,
    /// The outline's color the file states.
    pub line: Option<String>,
    /// No outline is drawn.
    pub no_line: bool,
    /// The outline's width in pixels at 96 dots per inch.
    pub width: Option<f64>,
    /// The outline's `a:prstDash`.
    pub dash: Option<String>,
    /// The shadow it throws.
    pub shadow: Option<ShadowView>,
}

/// A shadow with its lengths in pixels at 96 dots per inch.
#[derive(Clone, Debug, PartialEq)]
pub struct ShadowView {
    /// How far it lies to the right and down.
    pub offset: (f64, f64),
    /// How far its edge fades.
    pub blur: f64,
    pub color: String,
    /// How opaque it is, from 0 to 1.
    pub opacity: f64,
}

impl ShadowView {
    /// The view of a shadow whose color is resolved; `None` for one in a color of the theme.
    pub fn of(shadow: &calc_doc_model::ShapeShadow) -> Option<Self> {
        use calc_doc_model::ShapeColour;
        let (rgb, opacity) = match &shadow.colour {
            ShapeColour::Rgb(rgb) => (*rgb, 1.),
            ShapeColour::Modified(base, modifiers) => match **base {
                ShapeColour::Rgb(rgb) => (rgb, crate::shape_colour::modify(rgb, modifiers).alpha),
                _ => return None,
            },
            ShapeColour::Scheme(_) => return None,
        };
        let (down, right) = libm::sincos((shadow.direction as f64 / 60_000.).to_radians());
        let distance = shadow.distance as f64 / 9525.;
        Some(Self { offset: (right * distance, down * distance), blur: shadow.blur as f64 / 9525., color: format!("{rgb:06X}"), opacity })
    }
}

/// A fill that runs from color to color.
#[derive(Clone, Debug, PartialEq)]
pub struct GradientView {
    /// Where each color stands, from 0 to 1.
    pub stops: Vec<(f64, String)>,
    /// Its direction in degrees, clockwise from the right; `None` runs from `focus` outward.
    pub angle: Option<f64>,
    /// Where one without a direction begins, in parts of the width and the height.
    pub focus: (f64, f64),
    /// No gradient but a pattern of this preset (`a:pattFill prst`), in the first color on the second.
    pub pattern: Option<String>,
}

/// The markers of a line or scatter series.
#[derive(Clone, Debug, PartialEq)]
pub struct MarkerView {
    /// `circle`, `square`, `diamond`, `triangle`, `x`, `star`, `plus`, `dot` or `dash`.
    pub symbol: String,
    /// The marker's size in pixels at 96 dots per inch.
    pub size: f64,
    /// Its own fill and outline.
    pub paint: PaintView,
    /// The file names no symbol: where each point has its own color it has its own symbol too.
    pub automatic: bool,
}

/// Excel's automatic markers, in the order it gives them to the series, or to the points that vary.
pub fn automatic_symbol(index: usize) -> &'static str {
    const SYMBOLS: [&str; 9] = ["diamond", "square", "triangle", "x", "star", "circle", "plus", "dot", "dash"];
    SYMBOLS[index % SYMBOLS.len()]
}

/// One series as the chart shows it now.
#[derive(Clone, Debug, PartialEq)]
pub struct SeriesView {
    /// Its number in the chart (`c:idx`).
    pub index: u32,
    /// A bar's or an area's fill and border, or a line's line.
    pub paint: PaintView,
    /// The points of a line or scatter series that are marked; `None` for a bare line.
    pub marker: Option<MarkerView>,
    /// The points marked in a way of their own, by index; `None` for one without a mark.
    pub point_markers: Vec<(usize, Option<MarkerView>)>,
    /// The line is a curve through its points.
    pub smooth: bool,
    /// The points at #N/A that a line goes straight past, whatever it does at an empty cell.
    pub passed: Vec<usize>,
    /// The paint of a column or bar of a negative value, where it has one of its own.
    pub negative: Option<PaintView>,
    /// The points painted by themselves, by index.
    pub points: Vec<(usize, PaintView)>,
    /// How far a pie's or doughnut's slices are moved out, as a share of the radius: the series' own (`None`) and that
    /// of its points.
    pub exploded: Vec<(Option<usize>, f64)>,
    /// Display name resolved for the series.
    pub name: String,
    /// The categories (a scatter's X values), one per point; `None` for a blank.
    pub categories: Vec<Option<CalcValue>>,
    /// The values (a scatter's Y values); `None` is a gap.
    pub values: Vec<Option<f64>>,
    /// A hierarchy chart's category levels above the leaves, nearest first (see `ChartSeries::outer_levels`).
    pub outer_levels: Vec<Vec<Option<String>>>,
    /// Displayable live value labels, when the source format is supported.
    pub value_labels: Vec<Option<String>>,
    /// The series' colour, `RRGGBB`.
    pub color: String,
    /// A direct series colour takes precedence over automatic point colours.
    pub explicit_color: bool,
    /// Whether any values, categories/X coordinates or series name use the file's saved data.
    pub cached: bool,
    /// A bubble series' sizes, one per point.
    pub sizes: Vec<Option<f64>>,
    /// The series' trendlines as the file states them, the colour resolved to `RRGGBB` (the series' when unstated).
    pub trendlines: Vec<(calc_doc_model::ChartTrendline, String)>,
    /// The series' error bars as the file states them.
    pub error_bars: Vec<calc_doc_model::ChartErrorBars>,
    /// What the series' labels show (its own `dLbls`, else its plot's), and each value as its cell shows it when
    /// they show values (empty when the cells' formats are not ones the session renders).
    pub labels: Option<calc_doc_model::ChartLabels>,
    /// Source value labels indexed by point when formatting is available.
    pub label_values: Vec<Option<String>>,
    /// The same for each point whose labels have a number format of their own.
    pub formatted_values: Vec<Option<String>>,
    /// The texts of the cells that the labels can show, by point.
    pub label_cells: Vec<Option<String>>,
}

/// One plot of a chart.
#[derive(Clone, Debug, PartialEq)]
pub struct PlotView {
    /// Plot geometry used to draw the series.
    pub kind: ChartKind,
    /// `stacked` or `percentStacked` grouping: each series is drawn on those before it.
    pub stacked: bool,
    /// Whether the stack is expressed as percentages of its category total.
    pub percent: bool,
    /// Each point its own colour (a pie's slices).
    pub vary_colors: bool,
    /// Series in plot order.
    pub series: Vec<SeriesView>,
    /// Identifiers of the axes used by this plot.
    pub axis_ids: Vec<u32>,
    /// Drawn flat from a 3-D plot (`bar3DChart`, `line3DChart`, `area3DChart`, `pie3DChart`).
    pub three_d: bool,
    /// A radar's style: `standard`, `marker` or `filled`.
    pub style: Option<String>,
    /// Bubble scale as a percentage of the default size.
    pub bubble_scale: f64,
    /// The gap between a bar plot's categories, as a share of a bar's width.
    pub bar_gap: f64,
    /// How far a category's bars lie over each other, as a share of a bar's width; negative for a gap.
    pub bar_overlap: f64,
    /// Whether the bubble size denotes its width. The default is area.
    pub bubble_width: bool,
    /// Whether a stock or line plot shows high-low lines.
    pub high_low_lines: bool,
    /// Their outline, as the file states it.
    pub high_low_paint: PaintView,
    /// Whether line or area points are connected to their category axis by drop lines.
    pub drop_lines: bool,
    /// Their outline, as the file states it.
    pub drop_paint: PaintView,
    /// How the file paints the bars from the opening to a higher and to a lower closing price.
    pub up_paint: PaintView,
    /// The bars down to a lower closing price.
    pub down_paint: PaintView,
    /// A waterfall's subtotal points, by index.
    pub subtotals: Vec<u32>,
    /// A box and whisker's quartile method (inclusive or exclusive) and what it shows: mean markers, mean line,
    /// outliers, inner points.
    pub box_inclusive: bool,
    /// Histogram binning options, with `None` selecting automatic binning.
    pub binning: Option<calc_doc_model::Binning>,
    /// Whether the histogram includes a cumulative percentage line.
    pub pareto: bool,
    /// The hole of a doughnut, as a share of its width.
    pub hole: f64,
    /// Where the first slice of a pie or doughnut starts, in degrees clockwise from the top.
    pub first_slice: f64,
    /// The second plot of a pie of pie or a bar of pie.
    pub second: Option<SecondPlot>,
    /// A surface plot drawn as a wireframe.
    pub wireframe: bool,
    /// An Excel 2016 chart's gap between bars as a share of a bar (`None`: the kind's default).
    pub gap_width: Option<f64>,
    /// Visibility of mean markers, mean line, outliers and inner points, in that order.
    pub box_visibility: [bool; 4],
    /// Whether stock plots show bars between the opening and closing values.
    pub up_down_bars: bool,
}

/// Whether a plot of this kind can have a third axis. A surface seen from above has one too.
fn in_space(kind: &str) -> bool {
    kind.contains("3D") || kind == "surfaceChart"
}

/// What stands beside a pie and shows some of its slices, which the pie draws as one.
#[derive(Clone, Debug, PartialEq)]
pub struct SecondPlot {
    /// A column of bars and not a pie.
    pub bar: bool,
    /// The slices it shows, from 0.
    pub points: Vec<usize>,
    /// Its size as a share of the pie's.
    pub size: f64,
    /// The way between the two, as a share of its own radius.
    pub gap: f64,
    /// Whether lines join it to the slice it is of.
    pub lines: bool,
    pub line: PaintView,
}

/// The points of a pie's `values` that stand in its second plot by the plot's settings (`splitType`, `splitPos` and
/// `custSplit` of the file). Without a setting a third of them does, the last ones: that this is rounded up is ASSUMED
/// (Excel 16.0.20729 takes two of six).
pub fn second_plot_points(settings: &std::collections::BTreeMap<String, String>, values: &[Option<f64>]) -> Vec<usize> {
    let count = values.len();
    let split = settings.get("splitPos").and_then(|text| text.trim().parse::<f64>().ok());
    let below = |test: &dyn Fn(f64) -> bool| (0..count).filter(|at| values[*at].is_some_and(test)).collect::<Vec<_>>();
    let last = |points: usize| (count - points.min(count)..count).collect::<Vec<_>>();
    match settings.get("splitType").map(String::as_str) {
        Some("cust") => {
            let points = settings.get("custSplit").map(String::as_str).unwrap_or_default();
            points.split(',').filter_map(|point| point.parse().ok()).filter(|point| *point < count).collect()
        }
        Some("val") => below(&|value| value < split.unwrap_or(0.)),
        Some("percent") => {
            let total: f64 = values.iter().flatten().filter(|value| **value > 0.).sum();
            let limit = split.unwrap_or(0.);
            // Without a quotient, which would be rounded: 194 of 776 is 25 percent.
            below(&|value| if total > 0. { value * 100. < limit * total } else { 0. < limit })
        }
        Some("pos") if split.is_some() => last(split.unwrap_or(0.).max(0.) as usize),
        _ => last(count.div_ceil(3)),
    }
}

/// What the parts of a chart look like that state nothing about it: Excel's defaults for what a file leaves out
/// (docs/research/charts-2026-12-23). Widths are in pixels at 96 dots per inch, colors `RRGGBB`.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartDefaults {
    /// Three times the width of `grid_width`.
    pub series_width: f64,
    /// The theme's first line width; without a theme that is one point.
    pub grid_width: f64,
    pub grid: String,
    pub minor_grid: String,
    pub border: String,
    pub axis: String,
}

impl ChartDefaults {
    fn new(theme: &[i64], older: bool) -> Self {
        let width = theme.first().copied().filter(|width| *width > 0);
        let pixels = width.unwrap_or(12_700) as f64 / 9525.;
        let line = match (older, width) {
            (false, _) => "000000",
            (true, Some(_)) => "868686",
            (true, None) => "898989",
        };
        ChartDefaults {
            series_width: 3. * pixels,
            grid_width: pixels,
            grid: line.into(),
            minor_grid: if width.is_some() { "B7B7B7" } else { "BCBCBC" }.into(),
            border: "898989".into(),
            axis: line.into(),
        }
    }
}

/// One chart as a skin draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartView {
    /// The frame's name (`Chart 1`).
    pub name: String,
    /// The frame's alternative text.
    pub description: Option<String>,
    /// Package part path identifying this chart.
    pub part: String,
    /// Position and sizing behavior on the worksheet.
    pub place: ChartPlace,
    /// Display title, when present.
    pub title: Option<String>,
    /// The legend's position (`r`, `l`, `t`, `b`, `tr`), `None` without a legend.
    pub legend: Option<String>,
    /// Plots in chart display order.
    pub plots: Vec<PlotView>,
    /// Axis definitions referenced by the plots, the colors of their lines and gridlines resolved to `RRGGBB`.
    pub axes: Vec<calc_doc_model::ChartAxis>,
    /// The fill and outline of the whole chart and of its plot area.
    pub area_paint: PaintView,
    pub plot_paint: PaintView,
    /// The table under the plot, its colors resolved.
    pub data_table: Option<calc_doc_model::ChartDataTable>,
    /// What is drawn where the chart states nothing.
    pub defaults: ChartDefaults,
    /// The corners of the chart area are round.
    pub rounded: bool,
    /// The title and the legend lie over the plot, which leaves them no room.
    pub title_over: bool,
    pub legend_over: bool,
    /// The title is bold unless its text says otherwise.
    pub title_bold: bool,
    /// A line goes straight on over an empty cell.
    pub blanks_spanned: bool,
    /// Workbook format profile used to render explicit axis labels.
    pub format_profile: calc_fml::FormatProfile,
    /// Workbook date system used to interpret serial dates.
    pub date_system: calc_func::locale::DateSystem,
    /// The theme's accent colours, accent1 to accent6, `RRGGBB`: a varied plot's point colours.
    pub palette: Vec<String>,
    /// The shapes that lie in the chart, from the back to the front, and what they are drawn with: the theme's colours
    /// and the widths of its lines in EMU.
    pub shapes: Vec<calc_doc_model::ChartShape>,
    pub theme: Vec<String>,
    pub theme_lines: Vec<i64>,
    /// The theme's typeface for text, of a chart that names none.
    pub body_font: String,
    /// Default chart text style.
    pub text_style: calc_doc_model::ChartTextStyle,
    /// Text style overrides keyed by chart element.
    pub element_text: std::collections::BTreeMap<String, calc_doc_model::ChartTextStyle>,
    /// The fill and outline behind the titles and the legend, and how far a text is turned (60000ths of a degree
    /// clockwise), by the same keys.
    pub element_paint: std::collections::BTreeMap<String, PaintView>,
    pub element_turn: std::collections::BTreeMap<String, i32>,
    /// The number formats of the value axes that have none of their own, by the axis: they write numbers as the first
    /// cell of their first series does (Excel 16.0.20729).
    pub linked_formats: std::collections::BTreeMap<u32, String>,
    /// Where someone put an element ([`calc_doc_model::Chart::element_place`]).
    pub element_place: std::collections::BTreeMap<String, calc_doc_model::ChartPlace>,
    /// The entries the legend leaves out, by their number.
    pub legend_hidden: std::collections::BTreeSet<u32>,
    /// The frame's width and height in points where the sheet now puts it (an automatic value axis fits its major
    /// unit to the chart's height, dc-zjsg.13); `None` where it is not known.
    pub size: Option<(f64, f64)>,
}

/// The Office theme of a workbook that current Excel creates, in scheme order (dk1, lt1, dk2, lt2, the accents,
/// hlink, folHlink). A workbook without a theme part has it for everything: cells, sheet tabs, charts, tables and
/// shapes (measured on 16.0.20625, dc-e0v7r.2).
const OFFICE_THEME: [&str; 12] = [
    "000000", "FFFFFF", "0E2841", "E8E8E8", "156082", "E97132", "196B24", "0F9ED5", "A02B93", "4EA72E", "467886", "96607D",
];

impl HostState {
    /// The workbook theme's twelve colours as `RRGGBB` in scheme order (dk1, lt1, dk2, lt2, accent1 to
    /// accent6, hlink, folHlink): the Office theme's when the workbook has no theme part.
    pub fn theme_colours(&self) -> &[String] {
        static OFFICE: std::sync::LazyLock<Vec<String>> =
            std::sync::LazyLock::new(|| OFFICE_THEME.iter().map(|&rgb| rgb.to_owned()).collect());
        if let Some(theme) = &self.styles().theme {
            return &theme.colors;
        }
        match self.loaded.theme_colors() {
            [] => &OFFICE,
            own => own,
        }
    }

    /// The colors and typefaces of the theme, as a change of one of them begins.
    pub(crate) fn theme_looks(&self) -> calc_doc_model::ThemeLooks {
        let office = OFFICE_THEME.iter().map(|&rgb| rgb.to_owned());
        let own = self.theme_colours();
        calc_doc_model::ThemeLooks {
            colors: office.enumerate().map(|(at, office)| own.get(at).filter(|rgb| rgb.len() == 6).cloned().unwrap_or(office)).collect(),
            fonts: [self.theme_typeface(Some("+mj-lt")), self.theme_typeface(None)],
        }
    }

    /// The typeface a chart's or a shape's text has: its own, or the theme's where it names none or names the theme's
    /// (`+mn-lt` for text, `+mj-lt` for headings). Without one there, the Office theme's of current Excel.
    pub fn theme_typeface(&self, named: Option<&str>) -> String {
        let heading = match named {
            Some(name) if name.starts_with("+mj") => true,
            Some(name) if !name.is_empty() && !name.starts_with("+mn") => return name.to_owned(),
            _ => false,
        };
        let own = &self.styles().theme.as_ref().map_or_else(|| self.loaded.theme_fonts(), |theme| &theme.fonts)[usize::from(!heading)];
        if own.is_empty() {
            if heading { "Aptos Display" } else { "Aptos Narrow" }.to_owned()
        } else {
            own.clone()
        }
    }

    /// The fills and shadows of the theme, for a shape's style.
    pub fn theme_formats(&self) -> &calc_doc_model::ThemeFormats {
        self.loaded.theme_formats()
    }

    /// The widths in EMU of the theme's line styles, for a shape's `a:lnRef` (dc-zjsg.2).
    pub fn theme_line_widths(&self) -> &[i64] {
        self.loaded.theme_line_widths()
    }

    /// The workbook's accent1–accent6; one that its theme does not give is the Office theme's.
    pub fn theme_accent(&self, index: usize) -> Option<String> {
        let office = OFFICE_THEME[4..10].get(index)?;
        let own = self.theme_colours().get(4 + index).filter(|c| c.len() == 6);
        Some(own.map_or_else(|| (*office).to_owned(), Clone::clone))
    }

    /// Visible charts and series on `sheet` in drawing order, and the count of unread charts.
    pub fn charts(&self, sheet: SheetId) -> (Vec<ChartView>, usize) {
        self.charts_matching(sheet, |chart| !chart.hidden, false)
    }

    /// As [`HostState::charts`], without the charts set not to print.
    pub fn printed_charts(&self, sheet: SheetId) -> (Vec<ChartView>, usize) {
        self.charts_matching(sheet, |chart| chart.prints && !chart.hidden, false)
    }

    pub(crate) fn chart_view_by_part(
        &self,
        sheet: SheetId,
        part: &str,
        include_unplotted: bool,
    ) -> Option<ChartView> {
        self.charts_matching(sheet, |chart| chart.part == part, include_unplotted)
            .0
            .into_iter()
            .next()
    }

    /// Projects the uniquely named chart on a worksheet without reading unrelated series.
    pub fn chart_named(&self, sheet: SheetId, name: &str) -> Option<ChartView> {
        if !self.has_named_chart(sheet, name) {
            return None;
        }
        self.charts_matching(sheet, |chart| chart.name == name, false)
            .0
            .into_iter()
            .next()
    }

    /// Whether a name identifies exactly one chart on the worksheet.
    pub fn has_named_chart(&self, sheet: SheetId, name: &str) -> bool {
        self.model()
            .definitions()
            .charts(sheet)
            .iter()
            .filter(|chart| chart.name == name)
            .take(2)
            .count()
            == 1
    }

    fn charts_matching(
        &self,
        sheet: SheetId,
        include: impl Fn(&calc_doc_model::Chart) -> bool,
        include_unplotted: bool,
    ) -> (Vec<ChartView>, usize) {
        self.charts_drawn(sheet, self.model().definitions().charts(sheet), include, include_unplotted)
    }

    /// A chart of the sheet as it would be drawn if it were `chart`.
    pub fn chart_drawn_as(&self, sheet: SheetId, chart: &calc_doc_model::Chart) -> Option<ChartView> {
        self.charts_drawn(sheet, std::slice::from_ref(chart), |_| true, false).0.pop()
    }

    fn charts_drawn(
        &self,
        sheet: SheetId,
        held: &[calc_doc_model::Chart],
        include: impl Fn(&calc_doc_model::Chart) -> bool,
        include_unplotted: bool,
    ) -> (Vec<ChartView>, usize) {
        // A sheet this session made has no loaded part and nothing unread (dc-oxh8w.23).
        let no_charts = calc_doc_model::SheetCharts::default();
        let read = match self.loaded.sheet(sheet) {
            Some(loaded) => loaded.charts(),
            None if self.model().sheet_by_id(sheet).is_some() => &no_charts,
            None => return (Vec::new(), 0),
        };
        let format_profile = self.entry_environment().profile.unwrap_or_else(|| calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs));
        let date_system = if self.declared_date1904() { calc_func::locale::DateSystem::System1904 } else { calc_func::locale::DateSystem::System1900 };
        let theme = self.theme_colours();
        let palette: Vec<String> = (0..6)
            .map(|i| self.theme_accent(i).expect("six theme accents"))
            .collect();
        let scheme_name = |name: &str| -> Option<String> {
            let slot = match name {
                "dk1" | "tx1" => 0,
                "lt1" | "bg1" => 1,
                "dk2" | "tx2" => 2,
                "lt2" | "bg2" => 3,
                accent => 3 + accent.strip_prefix("accent")?.parse::<usize>().ok()?,
            };
            if (4..10).contains(&slot) {
                return palette.get(slot - 4).cloned();
            }
            theme.get(slot).filter(|c| c.len() == 6).cloned()
        };
        // A scheme colour's name, then the modifiers of its element.
        let scheme = |colour: &str| -> Option<String> {
            let mut parts = colour.split('+');
            let name = parts.next()?;
            let own = name.len() == 6 && name.bytes().all(|b| b.is_ascii_hexdigit());
            let base = if own { name.to_owned() } else { scheme_name(name)? };
            let modifiers = parts
                .filter_map(|part| part.split_once('='))
                .filter_map(|(name, value)| Some((name.to_owned(), value.parse().ok()?)))
                .collect::<Vec<(String, i64)>>();
            let rgb = u32::from_str_radix(&base, 16).ok()?;
            Some(format!("{:06X}", crate::shape_colour::modify(rgb, &modifiers).rgb))
        };
        // A text's color and font without the names of the theme.
        let written = |style: &mut calc_doc_model::ChartTextStyle| {
            style.color = style.color.take().and_then(|color| {
                if color.len() == 6 && color.bytes().all(|b| b.is_ascii_hexdigit()) { Some(color) } else { scheme(&color) }
            });
            if style.family.as_deref().is_some_and(|name| name.starts_with('+')) {
                style.family = Some(self.theme_typeface(style.family.as_deref()));
            }
        };
        let resolved = |colour: &Option<String>| -> Option<String> {
            // Of a color that fades along a line, the first one.
            let colour = colour.as_deref()?;
            let colour = colour.strip_prefix("gradient:").and_then(|stops| stops.split('|').nth(1)?.split_once(':')).map_or(colour, |(_, first)| first);
            if colour.len() == 6 && colour.bytes().all(|b| b.is_ascii_hexdigit()) {
                Some(colour.to_ascii_uppercase())
            } else {
                scheme(colour)
            }
        };
        // A shadow in the color that shows.
        let shade = |shadow: &calc_doc_model::ShapeShadow| -> Option<calc_doc_model::ShapeShadow> {
            use calc_doc_model::ShapeColour;
            let (base, modifiers) = match &shadow.colour {
                ShapeColour::Modified(base, modifiers) => (&**base, modifiers.as_slice()),
                plain => (plain, &[][..]),
            };
            let mut color = match base {
                ShapeColour::Rgb(rgb) => format!("{rgb:06X}"),
                ShapeColour::Scheme(name) => name.clone(),
                ShapeColour::Modified(..) => return None,
            };
            for (name, value) in modifiers {
                color += &format!("+{name}={value}");
            }
            let shown = ShapeColour::Rgb(u32::from_str_radix(&resolved(&Some(color))?, 16).ok()?);
            let opacity = (crate::shape_colour::modify(0, modifiers).alpha * 100_000.).round() as i64;
            let colour = ShapeColour::Modified(Box::new(shown), vec![("alpha".to_owned(), opacity)]);
            Some(calc_doc_model::ShapeShadow { colour, ..shadow.clone() })
        };
        // The same kind of paint with the colors that show.
        let filled = |paint: &mut calc_doc_model::ChartPaint| {
            (paint.fill, paint.line) = (resolved(&paint.fill), resolved(&paint.line));
            paint.gradient.iter_mut().flat_map(|gradient| &mut gradient.stops).for_each(|(_, color)| *color = resolved(color));
            paint.shadow = paint.shadow.as_ref().and_then(shade);
        };
        let painted = |paint: &calc_doc_model::ChartPaint| PaintView {
            fill: resolved(&paint.fill),
            gradient: paint.gradient.as_ref().and_then(|gradient| {
                let mut stops: Vec<_> = gradient.stops.iter()
                    .filter_map(|(at, color)| {
                        let mut shown = resolved(color)?;
                        // How opaque it is there, where it lets something through.
                        if let Some(alpha) = color.as_deref()?.split('+').find_map(|part| part.strip_prefix("alpha=")?.parse::<f64>().ok()) {
                            shown = format!("{shown}/{}", alpha / 100_000.);
                        }
                        Some((f64::from(*at) / 100_000., shown))
                    }).collect();
                stops.sort_by(|a, b| a.0.total_cmp(&b.0));
                let angle = (!gradient.path).then(|| f64::from(gradient.angle.unwrap_or(0)) / 60_000.);
                // The middle of the rectangle that the colors begin at.
                let [left, top, right, bottom] = gradient.focus.unwrap_or([50_000; 4]).map(|side| f64::from(side) / 100_000.);
                let focus = ((left + 1. - right) / 2., (top + 1. - bottom) / 2.);
                (stops.len() > 1).then_some(GradientView { stops, angle, focus, pattern: gradient.pattern.clone() })
            }),
            opacity: paint.alpha.map(|alpha| f64::from(alpha.min(100_000)) / 100_000.),
            no_fill: paint.no_fill,
            line: resolved(&paint.line),
            no_line: paint.no_line,
            width: paint.width.map(|emu| f64::from(emu) / 9525.),
            dash: paint.dash.clone(),
            shadow: paint.shadow.as_ref().and_then(shade).as_ref().and_then(ShadowView::of),
        };
        // What this session changed is in the older fields, and counts before the paint read from the file.
        let framed = |paint: &calc_doc_model::ChartPaint, fill: &Option<String>, border: &calc_doc_model::ChartBorder| {
            let read = painted(paint);
            let no_line = border.none || read.no_line && *border == Default::default();
            PaintView {
                opacity: read.opacity.filter(|_| fill.is_none() || *fill == paint.fill),
                no_fill: read.no_fill && fill.is_none(),
                gradient: read.gradient.filter(|_| fill.is_none()),
                fill: resolved(fill).or(read.fill),
                line: resolved(&border.color).or(read.line).filter(|_| !no_line),
                no_line,
                width: border.width.filter(|_| !no_line).map(|emu| f64::from(emu) / 9525.),
                dash: border.dash.clone().filter(|_| !no_line),
                shadow: read.shadow,
            }
        };
        let origin = CellKey::new(sheet, 1, 1).expect("A1 is a cell");
        let mut views = Vec::new();
        let mut unread = read.unread;
        let layouts = self.chart_source_layouts(true);
        for chart in held.iter().filter(|chart| include(chart)) {
            let Some(place) = self.frame_place(sheet, &chart.anchor, chart.edit_as.as_deref(), chart.made)
            else {
                // Its cells were deleted: Excel deletes the chart with them.
                continue;
            };
            let chart = &*self.current_chart(sheet, chart);
            let layouts = layouts.as_ref().filter(|_| chart.plot_visible_only);
            let colours = chart.plots.iter().map(|plot| plot.series.len()).sum::<usize>();
            let defaults = ChartDefaults::new(self.theme_line_widths(), chart.looks.older);
            let plots = chart
                .plots
                .iter()
                .map(|plot| {
                    let lines = matches!(plot.kind.as_str(), "lineChart" | "line3DChart" | "areaChart" | "area3DChart" | "scatterChart" | "radarChart");
                    let blank = (lines && chart.looks.blanks == calc_doc_model::ChartBlanks::Zero).then_some(0.);
                    // Excel 16.0.20625 draws #N/A as an empty cell where the chart says so, as its new charts do.
                    let blank = [blank, blank.filter(|_| chart.looks.na_as_blank)];
                    let kind = match plot.kind.as_str() {
                        "barChart" | "bar3DChart"
                            if plot.bar_direction.as_deref() == Some("bar") =>
                        {
                            ChartKind::Bar
                        }
                        "barChart" | "bar3DChart" => ChartKind::Column,
                        "lineChart" | "line3DChart" => ChartKind::Line,
                        "areaChart" | "area3DChart" => ChartKind::Area,
                        "pieChart" | "pie3DChart" | "ofPieChart" => ChartKind::Pie,
                        "doughnutChart" => ChartKind::Doughnut,
                        "scatterChart" => ChartKind::Scatter,
                        "radarChart" => ChartKind::Radar,
                        "bubbleChart" => ChartKind::Bubble,
                        "stockChart" => ChartKind::Stock,
                        "cx:waterfall" => ChartKind::Waterfall,
                        "cx:funnel" => ChartKind::Funnel,
                        "cx:boxWhisker" => ChartKind::BoxWhisker,
                        "cx:clusteredColumn" => ChartKind::Histogram,
                        "surfaceChart" | "surface3DChart" => ChartKind::Surface,
                        "cx:treemap" => ChartKind::Treemap,
                        "cx:sunburst" => ChartKind::Sunburst,
                        other => ChartKind::Other(other.to_owned()),
                    };
                    let grouping = plot.grouping.as_deref().unwrap_or_default();
                    PlotView {
                        // A 3-D plot drawn flat leaves out its series axis, and the id 0 a clustered 3-D column names
                        // for the series axis it does not have.
                        axis_ids: if in_space(&plot.kind) {
                            plot.axis_ids
                                .iter()
                                .copied()
                                .filter(|id| {
                                    chart.axes.iter().any(|a| a.id == *id && a.kind != "serAx")
                                })
                                .collect()
                        } else {
                            plot.axis_ids.clone()
                        },
                        kind,
                        three_d: in_space(&plot.kind),
                        style: if plot.kind == "surfaceChart" { Some("above".into()) } else { plot.style.clone() },
                        bubble_scale: f64::from(plot.bubble_scale.unwrap_or(100).min(300)),
                        bar_gap: f64::from(plot.bar_gap.min(500)) / 100.,
                        // A 3-D plot states no overlap: its stacks always lie on each other.
                        bar_overlap: if plot.kind == "bar3DChart" && matches!(grouping, "stacked" | "percentStacked") {
                            1.
                        } else {
                            f64::from(plot.bar_overlap.clamp(-100, 100)) / 100.
                        },
                        bubble_width: plot.bubble_width,
                        high_low_lines: plot.high_low_lines,
                        high_low_paint: painted(&plot.high_low_paint),
                        drop_lines: plot.drop_lines,
                        drop_paint: painted(&plot.drop_paint),
                        up_paint: painted(&plot.up_paint),
                        down_paint: painted(&plot.down_paint),
                        subtotals: plot.subtotals.clone(),
                        box_inclusive: plot.box_inclusive,
                        binning: plot.binning.clone(),
                        pareto: plot.pareto,
                        hole: f64::from(plot.hole.min(90)) / 100.,
                        first_slice: f64::from(plot.first_slice),
                        second: None,
                        wireframe: plot.wireframe,
                        gap_width: plot
                            .gap_width
                            .as_deref()
                            .and_then(|g| g.trim().parse().ok())
                            .filter(|g: &f64| g.is_finite() && *g >= 0.0),
                        box_visibility: plot.box_visibility.unwrap_or([true, false, true, false]),
                        up_down_bars: plot.up_down_bars,
                        stacked: matches!(grouping, "stacked" | "percentStacked"),
                        percent: grouping == "percentStacked",
                        vary_colors: plot.vary_colors,
                        series: plot
                            .series
                            .iter()
                            .filter(|series| include_unplotted || !series.filtered)
                            .filter_map(|series| {
                                let SourceValues { values, stored: cached, saved, missing } = match self.series_values(
                                    series.values.as_ref(), origin, layouts, blank,
                                ) {
                                    Some(points) => points,
                                    // Automation uses series positions in the underlying chart.
                                    None if include_unplotted => SourceValues::default(),
                                    None => return None,
                                };
                                let source_linked = if series.show_values.is_some() {
                                    series.value_labels_source_linked
                                } else {
                                    plot.value_labels_source_linked
                                };
                                let value_labels =
                                    if matches!(plot.kind.as_str(), "barChart" | "lineChart")
                                        && plot.show_values != Some(false)
                                        && series.show_values.or(plot.show_values) == Some(true)
                                    {
                                        self.simple_value_labels(
                                            series.values.as_ref(),
                                            &values,
                                            cached,
                                            source_linked,
                                            origin,
                                            layouts,
                                        )
                                    } else {
                                        Vec::new()
                                    };
                                let levels = if plot.kind.starts_with("cx:") || !series.outer_levels.is_empty() {
                                    self.category_levels(series, origin, layouts)
                                } else {
                                    None
                                };
                                let (categories, outer_levels) = levels.unwrap_or_else(|| {
                                    let read = series.categories.as_ref().map(|data| self.source_values(data, origin, layouts));
                                    (read.unwrap_or_default(), series.outer_levels.clone())
                                });
                                let mut saved = saved || categories.saved;
                                let mut categories = categories.values;
                                if let Some(data) = series.categories.as_ref().filter(|_| outer_levels.is_empty() && !matches!(plot.kind.as_str(), "scatterChart" | "bubbleChart")) {
                                    for (place, _, text) in self.numbers_as_text(data, origin, layouts, &categories) {
                                        categories[place] = Some(CalcValue::text(calc_doc_model::value::ExcelText::from_utf16_code_units(text.encode_utf16().collect())));
                                    }
                                }
                                let names = series.name.as_ref().map(|data| self.source_values(data, origin, None)).unwrap_or_default();
                                saved |= names.saved;
                                let name = self.name_text(series.name.as_ref(), origin, &names.values)
                                    .unwrap_or_else(|| format!("Series{}", u64::from(series.index) + 1));
                                let color = series
                                    .fill
                                    .as_deref()
                                    .or(series.paint.fill.as_deref())
                                    // A style gives a line its color as that of its outline.
                                    .or_else(|| matches!(plot.kind.as_str(), "lineChart" | "scatterChart")
                                        .then(|| series.line.color.as_deref().or(series.paint.line.as_deref())).flatten())
                                    .and_then(|fill| {
                                        if fill.len() == 6
                                            && fill.chars().all(|c| c.is_ascii_hexdigit())
                                        {
                                            Some(fill.to_ascii_uppercase())
                                        } else {
                                            scheme(fill)
                                        }
                                    })
                                    .unwrap_or_else(|| automatic_colour(&palette, series.index as usize, colours));
                                let sizes = series
                                    .bubble_sizes
                                    .as_ref()
                                    .and_then(|data| self.series_values(Some(data), origin, layouts, [None; 2]))
                                    .unwrap_or_default();
                                saved |= sizes.saved;
                                let sizes = sizes.values;
                                let trendlines = series
                                    .trendlines
                                    .iter()
                                    .map(|t| {
                                        let colour = t
                                            .paint
                                            .line
                                            .as_deref()
                                            .and_then(|c| {
                                                if c.len() == 6
                                                    && c.chars().all(|c| c.is_ascii_hexdigit())
                                                {
                                                    Some(c.to_ascii_uppercase())
                                                } else {
                                                    scheme(c)
                                                }
                                            })
                                            .unwrap_or_else(|| color.clone());
                                        (t.clone(), colour)
                                    })
                                    .collect();
                                let labels = series
                                    .labels
                                    .clone()
                                    .or_else(|| plot.labels.clone())
                                    .filter(|l| {
                                        !l.deleted
                                            && (l.shows() || !l.points.is_empty())
                                    })
                                    .map(|mut labels| {
                                        written(&mut labels.text);
                                        filled(&mut labels.paint);
                                        filled(&mut labels.leader_paint);
                                        // The cell a point's label shows, as it reads now.
                                        for (_, point) in &mut labels.points {
                                            written(&mut point.text);
                                            filled(&mut point.paint);
                                            if let Some(source) = point.source.as_mut().filter(|source| source.formula.is_some()) {
                                                let read = self.source_values(source, origin, None);
                                                saved |= read.saved;
                                                let shown = read.values.into_iter().flatten().next();
                                                source.cache = vec![shown.map(|value| self.source_text(Some(source), origin, &value))];
                                            }
                                        }
                                        labels
                                    });
                                let label_values = if chart.data_table.is_some() || labels.as_ref().is_some_and(|l| {
                                    l.value || l.points.iter().any(|(_, p)| p.value || p.fields)
                                }) {
                                    self.simple_value_labels(
                                        series.values.as_ref(),
                                        &values,
                                        cached,
                                        true,
                                        origin,
                                        layouts,
                                    )
                                } else {
                                    Vec::new()
                                };
                                let formatted_values = labels.as_ref().map_or_else(Vec::new, |labels| {
                                    let format_of = |j: usize| {
                                        let own = labels.points.iter().find(|(at, _)| *at as usize == j).and_then(|(_, own)| own.number_format.as_ref());
                                        // A point that states none has that of the series.
                                        own.or(labels.number_format.as_ref()).filter(|(_, linked)| !linked).map(|(code, _)| code.as_str())
                                    };
                                    values.iter().enumerate().map(|(j, value)| {
                                        calc_func::cell_text(&format_profile, date_system, &CalcValue::number((*value)?), format_of(j)?).ok()
                                    }).collect()
                                });
                                // A custom amount (dc-zjsg.6) as its cells hold it now, in its data's cache.
                                let error_bars: Vec<_> = series
                                    .error_bars
                                    .iter()
                                    .map(|bars| {
                                        let mut bars = bars.clone();
                                        bars.paint.line = resolved(&bars.paint.line);
                                        for data in [&mut bars.plus, &mut bars.minus].into_iter().flatten() {
                                            let read = self.source_values(data, origin, layouts);
                                            saved |= read.saved;
                                            data.cache = read.values
                                                .iter()
                                                .map(|v| match v.as_ref().map(CalcValue::core_ref) {
                                                    Some(CoreRef::Number(n)) => Some(n.to_string()),
                                                    _ => None,
                                                })
                                                .collect();
                                            data.formula = None;
                                        }
                                        bars
                                    })
                                    .collect();
                                let paint = framed(&series.paint, &series.fill, &series.line);
                                let marked = match plot.kind.as_str() {
                                    "lineChart" => plot.markers || series.marker.is_some(),
                                    "stockChart" => series.marker.is_some(),
                                    "scatterChart" => true,
                                    "radarChart" => plot.style.as_deref() == Some("marker"),
                                    _ => false,
                                };
                                let own = series.marker.clone().unwrap_or_default();
                                let mark = |own: &calc_doc_model::ChartMarker| (own.symbol.as_deref() != Some("none")).then(|| MarkerView {
                                    symbol: own.symbol.clone().filter(|s| s != "auto" && s != "picture")
                                        .unwrap_or_else(|| automatic_symbol(series.index as usize).into()),
                                    size: own.size.map_or_else(
                                        || match own.symbol.as_deref() {
                                            // A stated symbol without a size has five points in Excel.
                                            Some(symbol) if symbol != "auto" => 5.,
                                            _ => automatic_marker(paint.width.unwrap_or(defaults.series_width) * 0.75),
                                        },
                                        |size| f64::from(size.clamp(2, 72)),
                                    ) * 96. / 72.,
                                    paint: painted(&own.paint),
                                    automatic: own.symbol.as_deref().is_none_or(|s| s == "auto"),
                                });
                                let marker = if marked { mark(&own) } else { None };
                                let point_markers = series.point_markers.iter()
                                    .map(|(at, marker)| (*at as usize, mark(marker)))
                                    .collect();
                                Some(SeriesView {
                                    index: series.index,
                                    paint: PaintView {
                                        // The series' color is said once, and a line's own color is that one.
                                        fill: None,
                                        // An outline of no stated width in the series' own color does not show.
                                        line: paint.line.filter(|line| {
                                            !matches!(plot.kind.as_str(), "lineChart" | "scatterChart")
                                                && (paint.width.is_some() || *line != color)
                                        }),
                                        ..paint
                                    },
                                    marker,
                                    point_markers,
                                    smooth: series.smooth,
                                    passed: if chart.looks.na_as_blank { Vec::new() } else { missing },
                                    negative: series.invert.then(|| match resolved(&series.invert_color) {
                                        Some(fill) => PaintView { fill: Some(fill), ..PaintView::default() },
                                        None => PaintView {
                                            fill: Some("FFFFFF".into()),
                                            line: Some("000000".into()),
                                            ..PaintView::default()
                                        },
                                    }),
                                    points: series.points.iter().map(|(at, paint)| (*at as usize, painted(paint))).collect(),
                                    exploded: series.exploded.iter()
                                        .map(|(at, percent)| (at.map(|at| at as usize), f64::from(*percent) / 100.)).collect(),
                                    labels,
                                    label_values,
                                    formatted_values,
                                    label_cells: self.label_cells(series.label_cells.as_ref(), origin, layouts, &mut saved),
                                    error_bars,
                                    trendlines,
                                    sizes,
                                    name,
                                    categories,
                                    values,
                                    outer_levels,
                                    value_labels,
                                    color,
                                    explicit_color: series.fill.is_some() || series.paint.fill.is_some(),
                                    cached: saved,
                                })
                            })
                            .collect(),
                    }
                })
                .collect::<Vec<_>>();
            let mut plots = plots;
            for (view, plot) in plots.iter_mut().zip(&chart.plots).filter(|(_, plot)| plot.kind == "ofPieChart") {
                let Some(series) = view.series.first() else { continue };
                let share = |setting: &str| plot.settings.get(setting).and_then(|text| text.trim_end_matches('%').parse::<f64>().ok());
                view.second = Some(SecondPlot {
                    bar: plot.settings.get("ofPieType").is_some_and(|kind| kind == "bar"),
                    points: second_plot_points(&plot.settings, &series.values),
                    size: share("secondPieSize").unwrap_or(75.).clamp(5., 200.) / 100.,
                    gap: f64::from(plot.bar_gap.min(500)) / 100.,
                    lines: plot.settings.contains_key("serLines"),
                    line: painted(&plot.series_lines_paint),
                });
            }
            if plots.is_empty() && chart.shapes.is_empty() {
                unread += 1;
                continue;
            }
            // Without a title of its own, a chart of one series shows the series' name, unless the
            // title was deleted.
            let title = self.shown_chart_title(sheet, chart);
            views.push(ChartView {
                name: chart.name.clone(),
                description: chart.description.clone(),
                part: chart.part.clone(),
                size: self.place_size(&place),
                place,
                title,
                legend: chart.legend.clone(),
                area_paint: framed(&chart.area_paint, &chart.area_fill, &chart.area_border),
                plot_paint: framed(&chart.plot_paint, &chart.plot_fill, &chart.plot_border),
                data_table: chart.data_table.clone().map(|mut table| {
                    table.paint.line = resolved(&table.paint.line);
                    written(&mut table.text);
                    table
                }),
                defaults,
                rounded: chart.looks.rounded,
                title_over: chart.looks.title_over,
                legend_over: chart.looks.legend_over,
                title_bold: chart.looks.title_bold,
                blanks_spanned: chart.looks.blanks == calc_doc_model::ChartBlanks::Span,
                plots,
                palette: palette.clone(),
                shapes: chart.shapes.clone(),
                theme: if chart.shapes.is_empty() { Vec::new() } else { theme.to_vec() },
                theme_lines: if chart.shapes.is_empty() { Vec::new() } else { self.theme_line_widths().to_vec() },
                element_text: chart
                    .element_text
                    .iter()
                    .map(|(key, font)| {
                        let mut font = font.clone();
                        written(&mut font);
                        (key.clone(), font)
                    })
                    .collect(),
                element_paint: chart.element_paint.iter().map(|(key, paint)| (key.clone(), painted(paint))).collect(),
                element_turn: chart.element_turn.clone(),
                linked_formats: chart.axes.iter()
                    .filter(|axis| axis.kind == "valAx" && axis.number_format.is_none())
                    .filter_map(|axis| Some((axis.id, self.source_format(chart, axis.id, origin)?)))
                    .collect(),
                element_place: chart.element_place.clone(),
                legend_hidden: chart.legend_hidden.clone(),
                body_font: self.theme_typeface(None),
                text_style: {
                    let mut style = chart.text_style.clone();
                    written(&mut style);
                    style
                },
                // A 3-D chart drawn flat has no series (depth) axis.
                axes: chart
                    .axes
                    .iter()
                    .filter(|a| {
                        !(a.kind == "serAx" && chart.plots.iter().any(|p| in_space(&p.kind)))
                    })
                    .cloned()
                    .map(|mut axis| {
                        axis.title = self.shown_axis_title(sheet, &axis);
                        axis.line_color = axis.line_color.take().or_else(|| resolved(&axis.paint.line));
                        if matches!(axis.kind.as_str(), "catAx" | "dateAx") && (axis.number_format.is_none() || axis.auto) {
                            let format = chart.plots.iter().filter(|plot| plot.axis_ids.contains(&axis.id))
                                .flat_map(|plot| &plot.series)
                                .find_map(|series| series.categories.as_ref()?.formula.as_deref())
                                .and_then(|formula| self.number_format(self.chart_areas(formula, origin).first()?.first()));
                            // An automatic axis of cells without a date format counts them as names (Excel 16.0.20625,
                            // 25 December 2026).
                            let dates = format.is_some_and(crate::copy::date_format);
                            if axis.auto && axis.kind == "dateAx" && format.is_some() && !dates {
                                axis.kind = "catAx".into();
                            } else if axis.auto && axis.kind == "catAx" && dates {
                                // One of dates stands them at their true distances (Excel 16.0.20729).
                                axis.kind = "dateAx".into();
                            }
                            // Names that are numbers show as their cells do, unless the axis has a format of its own.
                            axis.number_format = axis.number_format.take().or_else(|| format.map(str::to_owned));
                        }
                        for lines in [&mut axis.major_gridlines, &mut axis.minor_gridlines].into_iter().flatten() {
                            lines.line = resolved(&lines.line);
                        }
                        axis
                    })
                    .collect(),
                format_profile: format_profile.clone(),
                date_system,
            });
        }
        (views, unread)
    }

    /// The number format of the cells that the value axis `axis` stands for, where it says more than General.
    fn source_format(&self, chart: &calc_doc_model::Chart, axis: u32, origin: CellKey) -> Option<String> {
        let formula = chart.plots.iter()
            .filter(|plot| plot.axis_ids.contains(&axis) && plot.grouping.as_deref() != Some("percentStacked"))
            .find_map(|plot| {
                // The horizontal axis of points shows their x.
                let of_x = matches!(plot.kind.as_str(), "scatterChart" | "bubbleChart") && plot.axis_ids.first() == Some(&axis);
                plot.series.iter().filter(|series| !series.filtered)
                    .find_map(|series| (if of_x { &series.categories } else { &series.values }).as_ref()?.formula.as_deref())
            })?;
        let code = self.number_format(self.chart_areas(formula, origin).first()?.first())?;
        (!code.eq_ignore_ascii_case("general")).then(|| code.to_owned())
    }

    /// What a chart's series were made from (dc-piw0.11 Q22): whether they run along rows, and the
    /// area that holds every cell they name, values, categories and names. Excel keeps this
    /// state on the chart; here it is read back from the series' references. `None` for a chart
    /// without a series that names cells.
    /// `=SERIES(…)` of the `number`th series of a chart, and the cells of its name, its categories and its values.
    pub fn chart_series_source(&self, sheet: SheetId, series: &calc_doc_model::ChartSeries, number: usize) -> (String, [Option<calc_value::GridArea>; 3]) {
        let area_of = |data: &Option<ChartData>| {
            let formula = data.as_ref()?.formula.as_deref()?.trim_start_matches('=');
            match self.resolve_reference_text(CellKey::new(sheet, 1, 1).ok()?, formula) {
                crate::ReferenceTarget::Area(area) => Some(area),
                _ => None,
            }
        };
        (series_formula(series, number), [&series.name, &series.categories, &series.values].map(area_of))
    }

    pub(crate) fn chart_source_of(
        &self,
        sheet: SheetId,
        chart: &calc_doc_model::Chart,
    ) -> Option<(bool, calc_value::GridArea)> {
        let origin = CellKey::new(sheet, 1, 1).ok()?;
        let area_of = |data: &Option<ChartData>| match self.resolve_reference_text(
            origin,
            data.as_ref()?.formula.as_deref()?.trim_start_matches('='),
        ) {
            crate::ReferenceTarget::Area(area) => Some(area),
            _ => None,
        };
        let series: Vec<&calc_doc_model::ChartSeries> =
            chart.plots.iter().flat_map(|p| p.series.iter()).collect();
        let first = series.first()?;
        let values = area_of(&first.values)?;
        let name = area_of(&first.name);
        let categories = area_of(&first.categories);
        // A row of values runs along rows, a column along columns; one cell is read from where its name sits
        // (left of it in a row series, above it in a column series), else from its categories.
        let rows = if values.column_count() > 1 && values.row_count() == 1 {
            true
        } else if values.row_count() > 1 && values.column_count() == 1 {
            false
        } else if let Some(name) = name {
            name.first().column() < values.first().column()
        } else if let Some(categories) = categories {
            categories.row_count() == 1 && categories.column_count() > 1
        } else {
            return None;
        };
        let (mut top, mut left) = (u32::MAX, u32::MAX);
        let (mut bottom, mut right) = (0, 0);
        for data in series
            .iter()
            .flat_map(|s| [&s.name, &s.categories, &s.values, &s.bubble_sizes])
        {
            let Some(area) = area_of(data) else { continue };
            if area.sheet() != values.sheet() {
                continue;
            }
            top = top.min(area.first().row());
            left = left.min(area.first().column());
            bottom = bottom.max(area.last().row());
            right = right.max(area.last().column());
        }
        let area = calc_value::GridArea::new(
            CellKey::new(values.sheet(), top, left).ok()?,
            CellKey::new(values.sheet(), bottom, right).ok()?,
        )
        .ok()?;
        Some((rows, area))
    }

    /// The cells a worksheet's chart is drawn from: its title's, and of its series the names, categories, values, bubble
    /// sizes, the amounts of the error bars and the cells of the labels. `None` without a chart of that name.
    pub fn chart_reads(&self, sheet: SheetId, name: &str) -> Option<Vec<calc_value::GridArea>> {
        if !self.has_named_chart(sheet, name) {
            return None;
        }
        let origin = CellKey::new(sheet, 1, 1).ok()?;
        let charts = self.model().definitions().charts(sheet);
        let chart = self.current_chart(sheet, charts.iter().find(|chart| chart.name == name)?);
        let mut areas = Vec::new();
        for formula in chart.formulas() {
            for area in self.chart_areas(formula, origin) {
                if !areas.contains(&area) {
                    areas.push(area);
                }
            }
        }
        Some(areas)
    }

    /// The chart's title as it shows: its own, or the automatic one.
    pub fn shown_chart_title(&self, sheet: SheetId, chart: &calc_doc_model::Chart) -> Option<String> {
        self.linked_title(sheet, chart.title_formula.as_ref())
            .or_else(|| chart.title.clone())
            .or_else(|| chart.title_series().map(|series| self.series_display_name(sheet, series, series.index as usize)))
            .or_else(|| chart.automatic_title().then(|| "Chart Title".into()))
    }

    /// The title of an axis as it shows.
    pub fn shown_axis_title(&self, sheet: SheetId, axis: &calc_doc_model::ChartAxis) -> Option<String> {
        self.linked_title(sheet, axis.title_formula.as_ref()).or_else(|| axis.title.clone())
    }

    /// The cell whose text a shape shows, as `=Sheet1!$A$1`, where it stands now.
    pub(crate) fn shape_text_link(&self, sheet: SheetId, shape: &calc_doc_model::Shape) -> Option<String> {
        let link = shape.text_link.as_ref()?;
        let still = shape.made || shape.text_link_now || self.axis_edits.is_empty();
        Some(if still { link.clone() } else { self.moved_reference(self.model(), link, sheet, 0) })
    }

    /// The shape as it shows: with the text of the cell it is linked to and the fill and shadow its style takes from the
    /// theme, and so for one in a group.
    pub fn shown_shape<'a>(&self, sheet: SheetId, shape: &'a calc_doc_model::Shape) -> std::borrow::Cow<'a, calc_doc_model::Shape> {
        if !shape.shows_a_cell() && !shape.is_styled() {
            return std::borrow::Cow::Borrowed(shape);
        }
        let mut shown = shape.clone();
        shown.children = shape.children.iter().map(|child| {
            let mut child = child.clone();
            child.made = shape.made;
            self.shown_shape(sheet, &child).into_owned()
        }).collect();
        if let Some(link) = self.shape_text_link(sheet, shape)
            && let Some(text) = self.linked_title(sheet, Some(&link))
        {
            shown.text = Some(text.split('\n').map(str::to_owned).collect());
            shown.equations.clear();
        }
        self.theme_formats().dress(&mut shown);
        std::borrow::Cow::Owned(shown)
    }

    /// The text of the cell a linked title shows as it is now; `None` for another title and a cell that cannot be read.
    pub(crate) fn linked_title(&self, sheet: SheetId, formula: Option<&String>) -> Option<String> {
        let source = ChartData { formula: Some(formula?.clone()), ..ChartData::default() };
        let origin = CellKey::new(sheet, 1, 1).ok()?;
        let read = self.source_values(&source, origin, None);
        (!read.stored).then(|| match read.values.into_iter().flatten().next() {
            Some(value) => self.source_text(Some(&source), origin, &value),
            None => String::new(),
        })
    }

    /// The name a series shows: the text of the cell it names, else `Series<n>` (dc-piw0 Q6).
    pub fn series_display_name(
        &self,
        sheet: SheetId,
        series: &calc_doc_model::ChartSeries,
        place: usize,
    ) -> String {
        let origin = CellKey::new(sheet, 1, 1).expect("A1 is a cell");
        series
            .name
            .as_ref()
            .map(|data| self.data_values(data, origin).0)
            .and_then(|names| self.name_text(series.name.as_ref(), origin, &names))
            .unwrap_or_else(|| format!("Series{}", place as u64 + 1))
    }

    /// The name that the cells of `source`, which hold `values`, give a series: the texts of several stand beside each
    /// other (Excel 16.0.20729). `None` when they hold nothing.
    fn name_text(&self, source: Option<&ChartData>, origin: CellKey, values: &[Option<CalcValue>]) -> Option<String> {
        let texts: Vec<_> = values.iter().flatten().map(|value| self.source_text(source, origin, value)).collect();
        (!texts.is_empty()).then(|| texts.join(" "))
    }

    /// The text of the cell that a series' name, a label or a title reads: a number under a number format shows as the cell shows it (Q22:
    /// a date label is `2023-03-15`), else its value as text.
    fn source_text(
        &self,
        source: Option<&ChartData>,
        origin: CellKey,
        value: &CalcValue,
    ) -> String {
        let shown = (|| {
            let formula = source?.formula.as_deref()?;
            let crate::ReferenceTarget::Area(area) =
                self.resolve_reference_text(origin, formula.trim_start_matches('='))
            else {
                return None;
            };
            (area.cell_count() == 1).then(|| self.formatted_number(area.first(), value))?
        })();
        shown.unwrap_or_else(|| text_of(value))
    }

    /// The texts of the cells that data labels show, as the cells show them.
    fn label_cells(&self, data: Option<&ChartData>, origin: CellKey, layouts: Option<&AxisLayouts>, saved: &mut bool) -> Vec<Option<String>> {
        let Some(data) = data else { return Vec::new() };
        let read = self.source_values(data, origin, layouts);
        *saved |= read.saved;
        let cells: Vec<_> = data.formula.as_deref().filter(|_| !read.stored).into_iter()
            .flat_map(|formula| self.chart_areas(formula, origin))
            .flat_map(|area| {
                let columns = area.first().column()..=area.last().column();
                (area.first().row()..=area.last().row()).flat_map(move |row| columns.clone().map(move |column| (area.sheet(), row, column)))
            })
            .filter_map(|(sheet, row, column)| CellKey::new(sheet, row, column).ok())
            .filter(|cell| layouts.is_none_or(|layouts| layouts.cell_visible(*cell)))
            .take(read.values.len())
            .collect();
        read.values.iter().enumerate()
            .map(|(at, value)| {
                let value = value.as_ref()?;
                Some(cells.get(at).and_then(|cell| self.formatted_number(*cell, value)).unwrap_or_else(|| text_of(value)))
            })
            .collect()
    }

    /// The number `value` of the cell at `at` as the cell's own format shows it; `None` for one that has none.
    fn formatted_number(&self, at: CellKey, value: &CalcValue) -> Option<String> {
        if !matches!(value.core_ref(), CoreRef::Number(_)) {
            return None;
        }
        let code = self.number_format(at)?;
        if code.eq_ignore_ascii_case("general") {
            return None;
        }
        let environment = self.entry_environment();
        let fallback;
        let profile = match environment.profile.as_ref() {
            Some(profile) => profile,
            None => {
                fallback = calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs);
                &fallback
            }
        };
        let system = if self.declared_date1904() {
            calc_func::locale::DateSystem::System1904
        } else {
            calc_func::locale::DateSystem::System1900
        };
        calc_func::cell_text(profile, system, value, code).ok()
    }

    /// The numbers among the texts that `data` reads, as their cells show them: names among which a text stands are all
    /// texts (Excel 16.0.20625, 25 December 2026). Each has its place among the points and its cell.
    fn numbers_as_text(&self, data: &ChartData, origin: CellKey, layouts: Option<&AxisLayouts>, values: &[Option<CalcValue>]) -> Vec<(usize, CellKey, String)> {
        let is = |test: fn(CoreRef<'_>) -> bool| values.iter().flatten().any(|value| test(value.core_ref()));
        let Some(formula) = data.formula.as_deref() else { return Vec::new() };
        if values.len() > crate::validation::LIST_LIMIT || !is(|value| matches!(value, CoreRef::Number(_))) || !is(|value| matches!(value, CoreRef::Text(_))) {
            return Vec::new();
        }
        let areas = self.chart_areas(formula, origin);
        if areas.iter().map(|area| area.cell_count()).sum::<u64>() > crate::validation::CHART_LIMIT {
            return Vec::new();
        }
        let cells: Vec<CellKey> = areas
            .iter()
            .flat_map(|area| {
                (area.first().row()..=area.last().row()).flat_map(move |row| {
                    (area.first().column()..=area.last().column()).filter_map(move |column| CellKey::new(area.sheet(), row, column).ok())
                })
            })
            .filter(|at| layouts.is_none_or(|layouts| layouts.cell_visible(*at)))
            .collect();
        if cells.len() != values.len() {
            return Vec::new();
        }
        let number = |(place, (at, value)): (usize, (CellKey, &Option<CalcValue>))| {
            let value = value.as_ref().filter(|value| matches!(value.core_ref(), CoreRef::Number(_)))?;
            Some((place, at, self.formatted_number(at, value).unwrap_or_else(|| text_of(value))))
        };
        cells.into_iter().zip(values).enumerate().filter_map(number).collect()
    }

    /// The numbers among the names of the workbook's charts, as their cells show them: what a save writes for them.
    pub(crate) fn shown_chart_names(&self) -> std::collections::BTreeMap<CellKey, String> {
        let mut shown = std::collections::BTreeMap::new();
        for (sheet, charts) in self.model.definitions().all_charts() {
            let Ok(origin) = CellKey::new(sheet, 1, 1) else { continue };
            for chart in charts {
                let chart = self.current_chart(sheet, chart);
                for series in chart.plots.iter().flat_map(|plot| &plot.series) {
                    if let Some(data) = series.categories.as_ref().filter(|data| !data.numeric && data.formula.is_some()) {
                        let read = self.source_values(data, origin, None);
                        shown.extend(self.numbers_as_text(data, origin, None, &read.values).into_iter().map(|(_, at, text)| (at, text)));
                    }
                }
            }
        }
        shown
    }

    /// A drawing point's cell where the session's insertions and deletions moved it, with its
    /// offset in pixels; `None` when its cell was deleted.
    fn chart_corner(sheet: SheetId, point: &DrawingPoint) -> Option<ChartCorner> {
        Some(ChartCorner {
            cell: CellKey::new(sheet, point.row + 1, point.column + 1).ok()?,
            dx: point.column_offset as f64 / EMU_PER_PIXEL,
            dy: point.row_offset as f64 / EMU_PER_PIXEL,
        })
    }

    /// The width and height in points of a frame at `place`: the rows and columns it spans (hidden ones count
    /// nothing) less and plus its corners' offsets, or its fixed size.
    pub(crate) fn place_size(&self, place: &ChartPlace) -> Option<(f64, f64)> {
        let points = 72.0 / crate::facts::REFERENCE_DPI;
        let size = match *place {
            ChartPlace::Sized { width, height, .. }
            | ChartPlace::Absolute { width, height, .. } => (width * points, height * points),
            ChartPlace::Cells { from, to } => {
                let sheet = from.cell.sheet();
                let width = (from.cell.column()..to.cell.column())
                    .map(|c| self.column_points(sheet, c))
                    .sum::<f64>()
                    + (to.dx - from.dx) * points;
                let height = (from.cell.row()..to.cell.row())
                    .map(|r| self.row_points(sheet, r))
                    .sum::<f64>()
                    + (to.dy - from.dy) * points;
                (width, height)
            }
        };
        (size.0.is_finite() && size.1.is_finite() && size.0 > 0.0 && size.1 > 0.0).then_some(size)
    }

    /// Where a drawing object's frame is: a two-cell anchor's corners, `editAs="oneCell"` (moves but does not size)
    /// reported as `Sized` from its top-left corner and `editAs="absolute"` as `Absolute`, using the current row heights
    /// and column widths (`shapes::kept_sizes` rewrites the stored anchor on row/column format changes and Save writes
    /// it, dc-zjsg.14). An object of the file has the anchor the file states, moved here through the session's row and
    /// column inserts and deletes as the save moves the stored part; one the session `made` has the anchor it has now.
    /// `None` where all its cells were deleted.
    pub fn frame_place(
        &self,
        sheet: SheetId,
        anchor: &ChartAnchor,
        edit_as: Option<&str>,
        made: bool,
    ) -> Option<ChartPlace> {
        let anchor = self.current_anchor(sheet, anchor, edit_as, made)?;
        let px = |emu: i64| emu as f64 / EMU_PER_PIXEL;
        Some(match &anchor {
            ChartAnchor::TwoCell { from, .. } if matches!(edit_as, Some("oneCell" | "absolute")) => {
                let (left, top, width, height) = self.anchor_rectangle(sheet, &anchor);
                let px = crate::facts::REFERENCE_DPI / 72.0;
                let (width, height) = (width * px, height * px);
                if edit_as == Some("absolute") {
                    ChartPlace::Absolute { x: left * px, y: top * px, width, height }
                } else {
                    ChartPlace::Sized { from: Self::chart_corner(sheet, from)?, width, height }
                }
            }
            ChartAnchor::TwoCell { from, to } => {
                ChartPlace::Cells { from: Self::chart_corner(sheet, from)?, to: Self::chart_corner(sheet, to)? }
            }
            ChartAnchor::OneCell { from, width, height } => {
                ChartPlace::Sized { from: Self::chart_corner(sheet, from)?, width: px(*width), height: px(*height) }
            }
            ChartAnchor::Absolute { x, y, width, height } => {
                ChartPlace::Absolute { x: px(*x), y: px(*y), width: px(*width), height: px(*height) }
            }
        })
    }

    /// An object's anchor on the sheet as it is now (see [`HostState::frame_place`]).
    pub(crate) fn current_anchor(&self, sheet: SheetId, anchor: &ChartAnchor, edit_as: Option<&str>, made: bool) -> Option<ChartAnchor> {
        let edits = self.axis_edits.iter().filter(|edit| !made && edit.sheet() == sheet);
        edits.copied().try_fold(anchor.clone(), |anchor, edit| calc_doc_model::moved_anchor(edit, &anchor, edit_as))
    }

    /// A chart's left, top, width and height in points as it stands now.
    pub(crate) fn frame_rectangle(&self, sheet: SheetId, chart: &calc_doc_model::Chart) -> (f64, f64, f64, f64) {
        let anchor = self.current_anchor(sheet, &chart.anchor, chart.edit_as.as_deref(), chart.made);
        self.anchor_rectangle(sheet, anchor.as_ref().unwrap_or(&chart.anchor))
    }

    /// The chart with its formulas as they read now: those of a chart the file holds are moved through the session's row
    /// and column inserts and deletes.
    pub fn current_chart<'a>(&self, sheet: SheetId, chart: &'a calc_doc_model::Chart) -> std::borrow::Cow<'a, calc_doc_model::Chart> {
        if chart.made || self.axis_edits.is_empty() {
            return std::borrow::Cow::Borrowed(chart);
        }
        let edits = chart.followed_edits;
        let mut chart = chart.clone();
        // The model's text names the sheets as they are called now, with those added since the file was opened.
        for formula in chart.formulas_mut() {
            *formula = self.moved_reference(self.model(), formula, sheet, edits);
        }
        std::borrow::Cow::Owned(chart)
    }

    /// The chart `now`, changed from [`Self::current_chart`] of `held`, as the model holds it: the formulas of a chart of
    /// the file name the rows and columns of the file, and what shows or saves them moves them again.
    pub(crate) fn stored_chart(
        &self, sheet: SheetId, held: &calc_doc_model::Chart, mut now: calc_doc_model::Chart,
    ) -> Result<calc_doc_model::Chart, String> {
        if held.made || self.axis_edits.is_empty() {
            return Ok(now);
        }
        let known: Vec<_> = held.formulas().map(|stored| (self.reference_since(held.followed_edits, stored, sheet), stored)).collect();
        for (place, formula) in now.formulas_mut().enumerate() {
            let same = known.get(place).into_iter().chain(&known).find(|(current, _)| current == formula);
            *formula = match same {
                Some((_, stored)) => (*stored).clone(),
                None => self.reference_in_file(held, formula, sheet)?,
            };
        }
        Ok(now)
    }

    /// The reference that [`Self::current_chart`] of `held` reads as `formula`. A cell inserted since the file was opened, or
    /// since the chart followed its table, has none.
    pub(crate) fn reference_in_file(&self, held: &calc_doc_model::Chart, formula: &str, sheet: SheetId) -> Result<String, String> {
        use calc_doc_model::{FormulaRewriter, NameScope, StructuralChange};
        let mut stored = formula.to_owned();
        for edit in self.axis_edits.iter().skip(held.followed_edits).rev() {
            let back = StructuralChange::Axis(crate::history::inverse_axis(edit));
            if let Some(next) = calc_engine::ReferenceRewriter.name(self.model(), &stored, NameScope::Sheet(sheet), &back) {
                stored = next;
            }
        }
        if self.reference_since(held.followed_edits, &stored, sheet) == formula {
            Ok(stored)
        } else {
            Err("Save and reopen before a chart of the file shows cells inserted since it was opened (dc-zjsg)".into())
        }
    }

    /// A reference that an object on `sheet` holds, rewritten through the session's row and column inserts and deletes: as
    /// a formula, so a relative one (`C5`) moves too, and as the save moves it.
    pub(crate) fn current_reference(&self, formula: &str, sheet: SheetId) -> String {
        self.sparkline_formula(sheet, "A1", formula)
    }

    /// A reference that was written on `sheet` when `edits` rows and columns had been inserted or deleted, as it is now.
    pub(crate) fn reference_since(&self, edits: usize, formula: &str, sheet: SheetId) -> String {
        self.moved_reference(self.model(), formula, sheet, edits)
    }

    /// [`Self::current_reference`] of a text that names the sheets as they are in `names`.
    fn moved_reference(&self, names: &calc_doc_model::ModelRoot, formula: &str, sheet: SheetId, from: usize) -> String {
        use calc_doc_model::{FormulaRewriter, NameScope, StructuralChange};
        let mut current = formula.to_owned();
        for edit in self.axis_edits.iter().skip(from) {
            if let Some(next) = calc_engine::ReferenceRewriter.name(
                names,
                &current,
                NameScope::Sheet(sheet),
                &StructuralChange::Axis(*edit),
            ) {
                current = next;
            }
        }
        current
    }

    /// A series' data as the workbook holds it now (its formula evaluated), else as the file
    /// cached it; and whether it is the cache.
    pub(crate) fn data_values(
        &self,
        data: &ChartData,
        origin: CellKey,
    ) -> (Vec<Option<CalcValue>>, bool) {
        self.chart_data_values(data, origin, None)
    }

    pub(crate) fn chart_source_layouts(&self, visible_only: bool) -> Option<AxisLayouts> {
        let layouts = visible_only.then(|| self.model.definitions().visible_axis_layouts())?;
        layouts.has_hidden_bands().then_some(layouts)
    }

    pub(crate) fn chart_data_values(
        &self,
        data: &ChartData,
        origin: CellKey,
        layouts: Option<&AxisLayouts>,
    ) -> (Vec<Option<CalcValue>>, bool) {
        let read = self.source_values(data, origin, layouts);
        (read.values, read.stored)
    }

    fn source_values(&self, data: &ChartData, origin: CellKey, layouts: Option<&AxisLayouts>) -> SourceValues<CalcValue> {
        if let Some((values, saved)) = data.formula.as_deref().and_then(|formula| self.chart_values(formula, origin, layouts)) {
            return SourceValues { values, stored: false, saved, missing: Vec::new() };
        }
        let cached = data
            .cache
            .iter()
            .map(|point| {
                point
                    .as_deref()
                    .map(|text| match text.trim().parse::<f64>() {
                        Ok(n) if data.numeric => CalcValue::number(n),
                        Err(_) if data.numeric && text.trim() == "#N/A" => CalcValue::error(calc_value::WorksheetErrorCode::NA),
                        _ => CalcValue::text(
                            calc_doc_model::value::ExcelText::from_utf16_code_units(
                                text.encode_utf16().collect(),
                            ),
                        ),
                    })
            })
            .collect();
        // Literal points are the chart source itself; only a failed reference uses a cache.
        let stored = data.formula.is_some();
        SourceValues { values: cached, stored, saved: stored, missing: Vec::new() }
    }

    /// The names of a hierarchy chart's categories as its cells hold them now, where their reference has several lines:
    /// the last level and the levels above it, nearest first. Its lines run as the values do.
    fn category_levels(
        &self,
        series: &ChartSeries,
        origin: CellKey,
        layouts: Option<&AxisLayouts>,
    ) -> Option<(SourceValues<CalcValue>, Vec<Vec<Option<String>>>)> {
        let area = |data: &Option<ChartData>| {
            let formula = data.as_ref()?.formula.as_deref()?;
            match self.resolve_reference_text(origin, formula.trim_start_matches('=')) {
                crate::ReferenceTarget::Area(area) => Some(area),
                _ => None,
            }
        };
        let (names, values) = (area(&series.categories)?, area(&series.values)?);
        let (rows, columns) = (names.row_count(), names.column_count());
        if rows == 1 || columns == 1 {
            return None;
        }
        let down = values.column_count() == 1 && values.row_count() == rows;
        if !down && !(values.row_count() == 1 && values.column_count() == columns) {
            return None;
        }
        let count = if down { columns } else { rows };
        let mut levels = (0..count)
            .map(|level| {
                let (first, last) = (names.first(), names.last());
                let (first, last) = if down {
                    (CellKey::new(names.sheet(), first.row(), first.column() + level), CellKey::new(names.sheet(), last.row(), first.column() + level))
                } else {
                    (CellKey::new(names.sheet(), first.row() + level, first.column()), CellKey::new(names.sheet(), first.row() + level, last.column()))
                };
                let text = reference_text(self, calc_value::GridArea::new(first.ok()?, last.ok()?).ok()?)?;
                self.chart_values(&text, origin, layouts)
            })
            .collect::<Option<Vec<_>>>()?;
        let saved = levels.iter().any(|(_, saved)| *saved);
        let leaves = SourceValues { values: levels.pop()?.0, stored: false, saved, missing: Vec::new() };
        let outer = levels
            .into_iter()
            .rev()
            .map(|(level, _)| level.into_iter().map(|name| name.map(|name| text_of(&name)).filter(|name| !name.is_empty())).collect())
            .collect();
        Some((leaves, outer))
    }

    pub(crate) fn series_source_visible(
        &self,
        series: &ChartSeries,
        origin: CellKey,
        layouts: Option<&AxisLayouts>,
    ) -> bool {
        layouts.is_none() || self.visible_series_points(series.values.as_ref(), origin, layouts).is_some()
    }

    fn visible_series_points(
        &self,
        data: Option<&ChartData>,
        origin: CellKey,
        layouts: Option<&AxisLayouts>,
    ) -> Option<SourceValues<CalcValue>> {
        let Some(data) = data else {
            return Some(SourceValues::default());
        };
        let read = self.source_values(data, origin, layouts);
        let hidden = layouts.is_some() && !read.stored && data.formula.is_some() && read.values.is_empty();
        (!hidden).then_some(read)
    }

    fn series_values(
        &self,
        data: Option<&ChartData>,
        origin: CellKey,
        layouts: Option<&AxisLayouts>,
        [blank, na]: [Option<f64>; 2],
    ) -> Option<SourceValues<f64>> {
        let SourceValues { values, stored, saved, .. } = self.visible_series_points(data, origin, layouts)?;
        let not_there = |value: &CalcValue| matches!(value.core_ref(), CoreRef::Error(calc_value::WorksheetErrorCode::NA));
        let missing = (0..values.len()).filter(|at| values[*at].as_ref().is_some_and(not_there)).collect();
        let values = values
            .iter()
            .map(|value| match value.as_ref().map(CalcValue::core_ref) {
                Some(CoreRef::Number(n)) => Some(n),
                None | Some(CoreRef::Empty) => blank,
                Some(CoreRef::Error(calc_value::WorksheetErrorCode::NA)) => na,
                // A text and an error count as zero, and TRUE as one (Excel 16.0.20625, 25 December 2026).
                Some(CoreRef::Text(_) | CoreRef::Error(_)) => Some(0.),
                Some(CoreRef::Logical(on)) => Some(f64::from(u8::from(on))),
                _ => None,
            })
            .collect();
        Some(SourceValues { values, stored, saved, missing })
    }

    /// Label live, directly referenced one-dimensional sources with a supported number format.
    fn simple_value_labels(
        &self,
        data: Option<&ChartData>,
        values: &[Option<f64>],
        cached: bool,
        source_linked: bool,
        origin: CellKey,
        layouts: Option<&AxisLayouts>,
    ) -> Vec<Option<String>> {
        if cached {
            return Vec::new();
        }
        let Some(formula) = data.and_then(|data| data.formula.as_deref()) else {
            return Vec::new();
        };
        let crate::ReferenceTarget::Area(area) =
            self.resolve_reference_text(origin, formula.trim_start_matches('='))
        else {
            return Vec::new();
        };
        if (area.row_count() != 1 && area.column_count() != 1)
            || (layouts.is_none() && area.cell_count() != values.len() as u64)
        {
            return Vec::new();
        }
        let cells: Vec<_> = (area.first().row()..=area.last().row())
            .flat_map(|row| (area.first().column()..=area.last().column()).map(move |col| (row, col)))
            .take(crate::validation::LIST_LIMIT)
            .filter_map(|(row, col)| CellKey::new(area.sheet(), row, col).ok())
            .filter(|cell| layouts.is_none_or(|layouts| layouts.cell_visible(*cell)))
            .collect();
        if cells.len() != values.len() {
            return Vec::new();
        }
        let environment = self.entry_environment();
        let fallback;
        let profile = match environment.profile.as_ref() {
            Some(profile) => profile,
            None => {
                fallback = calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs);
                &fallback
            }
        };
        let mut labels = Vec::with_capacity(values.len());
        let system = if self.declared_date1904() {
            calc_func::locale::DateSystem::System1904
        } else {
            calc_func::locale::DateSystem::System1900
        };
        for (at, value) in cells.into_iter().zip(values) {
            let Some(code) = self.number_format(at) else {
                return Vec::new();
            };
            if !source_linked && !code.eq_ignore_ascii_case("general") {
                return Vec::new();
            }
            let text = match value {
                None => None,
                Some(number) if code.eq_ignore_ascii_case("general") => {
                    Some(calc_func::general_format(profile, *number))
                }
                Some(number) => {
                    match calc_func::cell_text(profile, system, &CalcValue::number(*number), code) {
                        Ok(text) => Some(text),
                        Err(_) => return Vec::new(),
                    }
                }
            };
            labels.push(text);
        }
        labels
    }
}

/// What a chart reads of one of its sources.
struct SourceValues<T> {
    values: Vec<Option<T>>,
    /// They are the points the chart itself holds, for its reference cannot be read.
    stored: bool,
    /// Some of them come from the file and were not calculated here.
    saved: bool,
    /// Where numbers are read: the places that hold #N/A.
    missing: Vec<usize>,
}

impl<T> Default for SourceValues<T> {
    fn default() -> Self {
        SourceValues { values: Vec::new(), stored: false, saved: false, missing: Vec::new() }
    }
}

/// The formulas in the parts of the file's charts that the model does not hold, as the file has them: of a chart that
/// could not be read, or beside what is read of it. `None` where a part cannot be read.
pub(crate) fn unheld_references(host: &HostState) -> Option<Vec<String>> {
    let mut held = std::collections::BTreeMap::<String, usize>::new();
    for (_, charts) in host.loaded().model().definitions().all_charts() {
        for formula in charts.iter().flat_map(calc_doc_model::Chart::formulas) {
            *held.entry(formula.trim().to_owned()).or_default() += 1;
        }
    }
    let mut references = host.loaded().chart_references()?;
    // Each occurrence is one of the model's or not: the same text can stand in a place that is not read.
    references.retain(|text| match held.get_mut(text.trim()) {
        Some(count) if *count > 0 => {
            *count -= 1;
            false
        }
        _ => true,
    });
    Some(references)
}

/// The points, as the places of their series and their numbers, whose cells a cut takes while the series stays where it
/// is: such a point loses the look it had of its own (Excel 16.0.20729).
fn points_without_cells(
    host: &HostState, sheet: SheetId, chart: &calc_doc_model::Chart, moving: &calc_fml::reference::StructuralEdit, moves: &dyn Fn(&str) -> bool,
) -> Vec<(usize, u32)> {
    let (calc_fml::reference::StructuralEdit::MoveCells { area: source, .. }, Ok(origin)) = (moving, CellKey::new(sheet, 1, 1)) else { return Vec::new() };
    let layouts = host.model().definitions().visible_axis_layouts();
    let mut lost = Vec::new();
    for (place, series) in chart.plots.iter().flat_map(|plot| &plot.series).enumerate() {
        if series.points.is_empty() && series.point_markers.is_empty() && series.exploded.is_empty() {
            continue;
        }
        let Some(formula) = series.values.as_ref().and_then(|data| data.formula.as_deref()).filter(|formula| !moves(formula)) else { continue };
        let areas = host.chart_areas(formula, origin);
        if areas.iter().map(|area| area.cell_count()).sum::<u64>() > crate::validation::CHART_LIMIT {
            continue;
        }
        let cells = areas.iter().flat_map(|area| {
            (area.first().row()..=area.last().row())
                .flat_map(move |row| (area.first().column()..=area.last().column()).filter_map(move |column| CellKey::new(area.sheet(), row, column).ok()))
        });
        let shown = cells.filter(|at| !chart.plot_visible_only || layouts.cell_visible(*at));
        lost.extend((0..).zip(shown).filter(|(_, at)| source.contains(*at)).map(|(number, _)| (place, number)));
    }
    lost
}

/// The charts that show cells a cut moves, with their references where the cells are then, as every formula outside the
/// cut.
pub(crate) fn moved_sources(
    host: &HostState,
    moving: &calc_fml::reference::StructuralEdit,
) -> Result<Vec<crate::CellEdit>, String> {
    let refuse = |why: &str| Err(format!("The cut cannot be pasted here: {why} (dc-zjsg); nothing changed"));
    let model = host.model();
    let moved = |sheet: SheetId, text: &str| {
        let at = CellKey::new(sheet, 1, 1).ok()?;
        let text = text.trim();
        let (equals, text) = text.strip_prefix('=').map_or(("", text), |text| ("=", text));
        let formula = calc_doc_model::FormulaText::new(
            calc_doc_model::value::ExcelText::from_utf16_code_units(text.encode_utf16().collect()),
        ).ok()?;
        let next = calc_engine::move_references(model, &formula, at, moving)?.text().to_string_lossy();
        (next != text).then(|| format!("{equals}{next}"))
    };
    let mut edits = Vec::new();
    for (sheet, held) in model.definitions().all_charts() {
        let mut charts = held.to_vec();
        for chart in &mut charts {
            let now = host.current_chart(sheet, chart).into_owned();
            let lost = points_without_cells(host, sheet, &now, moving, &|formula| moved(sheet, formula).is_some());
            if lost.is_empty() && !now.formulas().any(|formula| moved(sheet, formula).is_some()) {
                continue;
            }
            // The stored text of a chart from the file still means the cells before the rows or columns moved.
            if !chart.made && !host.axis_edits.is_empty() {
                return refuse("a chart shows the cells after rows or columns were inserted or deleted; save and reopen first");
            }
            for formula in chart.formulas_mut() {
                if let Some(next) = moved(sheet, formula) {
                    *formula = next;
                }
            }
            for (place, number) in lost {
                let Some(series) = chart.plots.iter_mut().flat_map(|plot| &mut plot.series).nth(place) else { continue };
                series.points.retain(|(at, _)| *at != number);
                series.point_markers.retain(|(at, _)| *at != number);
                series.exploded.retain(|(at, _)| *at != Some(number));
            }
            if let Err(error) = host.loaded().check_chart_properties(sheet, chart) {
                return refuse(&format!("a chart shows the cells and cannot be changed: {error}"));
            }
        }
        if charts != held {
            edits.push(crate::CellEdit::Charts { sheet, charts });
        }
    }
    let first = model.sheets().first().map(|sheet| sheet.id());
    let Some(references) = unheld_references(host) else {
        return refuse("a chart could not be read");
    };
    if first.is_some_and(|sheet| references.iter().any(|text| moved(sheet, text).is_some())) {
        return refuse("a chart that isn't read in full shows the cells");
    }
    Ok(edits)
}

/// A value as a chart's label shows it: a text as it is, a number in its shortest form (the cell's
/// number format is not applied), a logical as TRUE or FALSE; anything else as nothing. A chart's
/// labels and a validation list's items show this.
pub fn text_of(value: &CalcValue) -> String {
    match value.core_ref() {
        CoreRef::Text(text) => text.to_string_lossy(),
        CoreRef::Number(n) => format!("{n}"),
        CoreRef::Logical(b) => if b { "TRUE" } else { "FALSE" }.to_owned(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod value_label_tests {
    use super::*;
    use crate::{HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent, WorkbookCommand};
    use std::sync::Arc;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn labels_use_live_general_values_and_refuse_saved_caches() {
        let bytes = include_bytes!("../tests/fixtures/dc_6yw/charts.xlsx");
        let mut session = HostSession::open(
            Arc::new(MemorySource::new(bytes.to_vec())),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        assert!(session.dispatch(SkinIntent::Recalculate).accepted());
        let host = session.host();
        let sheet = host.sheets()[0].id();
        let data = host.model().definitions().charts(sheet)[0].plots[0].series[0]
            .values
            .as_ref()
            .unwrap()
            .clone();
        let origin = CellKey::new(sheet, 1, 1).unwrap();
        let SourceValues { values, stored: cached, .. } = host.series_values(Some(&data), origin, None, [None; 2]).unwrap();
        assert!(!cached);
        let labels = host.simple_value_labels(Some(&data), &values, cached, false, origin, None);
        assert_eq!(
            labels,
            ["12", "18", "9", "22", "15", "27"].map(|s| Some(s.to_owned()))
        );
        assert!(
            host.simple_value_labels(Some(&data), &values, true, false, origin, None)
                .is_empty()
        );
        assert!(
            host.simple_value_labels(Some(&data), &values[..1], false, false, origin, None)
                .is_empty()
        );
        let cell = CellKey::new(sheet, 2, 2).unwrap();
        assert!(
            session
                .dispatch(SkinIntent::Command(WorkbookCommand::FormatCells {
                    areas: vec![calc_value::GridArea::cell(cell)],
                    patch: crate::FormatPatch {
                        number_format: Some("0.00".into()),
                        ..Default::default()
                    },
                }))
                .accepted()
        );
        assert!(
            session
                .host()
                .simple_value_labels(Some(&data), &values, false, false, origin, None)
                .is_empty()
        );
        let formatted =
            session
                .host()
                .simple_value_labels(Some(&data), &values, false, true, origin, None);
        assert_eq!(formatted.first().and_then(Option::as_deref), Some("12.00"));
    }
}

/// Title and legend visibility use the authored document command and its ordinary history.
pub(crate) fn prepare_properties(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    title: Option<String>,
    set_title: bool,
    legend: Option<bool>,
) -> Result<Vec<crate::CellEdit>, String> {
    if revision != host.revision().get() {
        return Err("The workbook changed; reopen the chart controls (dc-zjsg)".into());
    }
    // A sheet added since the file was opened has no loaded part (dc-oxh8w.23).
    let source = host.loaded().sheet(sheet);
    if source.is_none() && host.model().sheet_by_id(sheet).is_none() {
        return Err("The chart worksheet no longer exists".into());
    }
    if source.is_some_and(|s| s.is_macro_sheet()) || host.objects_are_protected(sheet) {
        return Err(
            "Editing charts on this protected or macro worksheet is not modelled (dc-zjsg)".into(),
        );
    }
    if host.loaded().workbook_part().ends_with(".bin") {
        return Err(
            "Save as XLSX and reopen before editing charts in an XLSB workbook (dc-zjsg)".into(),
        );
    }
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let index = charts
        .iter()
        .position(|c| c.part == part)
        .ok_or("The chart no longer belongs to this worksheet; reopen its controls")?;
    let original = charts[index].clone();
    let mut changed = original.clone();
    if set_title {
        changed.title = title;
        changed.title_formula = None;
        changed.auto_title_deleted = changed.title.is_none();
    }
    if let Some(show) = legend {
        changed.legend = if show {
            changed.legend.or_else(|| Some("r".into()))
        } else {
            None
        };
    }
    forget_removed(&mut changed);
    if changed == original {
        return Ok(Vec::new());
    }
    host.loaded()
        .check_chart_properties(sheet, &changed)
        .map_err(|e| e.to_string())?;
    charts[index] = changed;
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}

/// Edit one series through the retained chart writer. A missing index adds a series.
#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_series(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    plot: u32,
    series: Option<u32>,
    name: Option<String>,
    categories: Option<crate::ChartSeriesSource>,
    values: Option<crate::ChartSeriesSource>,
    remove: bool,
) -> Result<Vec<crate::CellEdit>, String> {
    // Reuse the chart target, protection, format and revision checks.
    prepare_properties(host, sheet, revision, part, None, false, None)?;
    if !host.axis_edits.is_empty() && file_held(host, part) {
        return Err("Save and reopen before editing chart sources after inserting or deleting rows or columns (dc-zjsg)".into());
    }
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let chart = charts
        .iter_mut()
        .find(|c| c.part == part)
        .ok_or("The chart is unavailable")?;
    if remove {
        let p = chart.plots.get_mut(plot as usize).ok_or("The chart plot is unavailable")?;
        series_can_change(p)?;
        let index = series.ok_or("Select a series to remove")?;
        let i = p.series.iter().position(|s| s.index == index).ok_or("The series changed; reopen its controls")?;
        if p.series.len() == 1 {
            return Err("Keep at least one series in a chart plot (dc-zjsg)".into());
        }
        p.series.remove(i);
    } else {
        put_series(host, sheet, chart, plot as usize, series, name, categories, values)?;
    }
    host.loaded()
        .check_chart_properties(sheet, chart)
        .map_err(|e| e.to_string())?;
    if charts == host.model().definitions().charts(sheet) {
        return Ok(Vec::new());
    }
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}

/// Whether a series of this plot can be changed, or one added to it.
fn series_can_change(plot: &calc_doc_model::ChartPlot) -> Result<(), String> {
    if !matches!(
        plot.kind.as_str(),
        "barChart" | "lineChart" | "areaChart" | "pieChart" | "doughnutChart" | "scatterChart" | "radarChart" | "bubbleChart"
    ) {
        return Err("Editing series of this chart type is not modelled (dc-zjsg)".into());
    }
    Ok(())
}

/// Changes the series with the number `series` of the plot, or gives the plot a new one. What is `None` stays. Returns
/// the series' number.
#[allow(clippy::too_many_arguments)]
pub(crate) fn put_series(
    host: &HostState,
    sheet: SheetId,
    chart: &mut calc_doc_model::Chart,
    plot: usize,
    series: Option<u32>,
    name: Option<String>,
    categories: Option<crate::ChartSeriesSource>,
    values: Option<crate::ChartSeriesSource>,
) -> Result<u32, String> {
    let next = chart
        .plots
        .iter()
        .flat_map(|p| &p.series)
        .map(|s| s.index)
        .chain(
            host.loaded()
                .model()
                .definitions()
                .charts(sheet)
                .iter()
                .filter(|c| c.part == chart.part)
                .flat_map(|c| &c.plots)
                .flat_map(|p| &p.series)
                .map(|s| s.index),
        )
        .max()
        .map_or(Some(0), |last| last.checked_add(1))
        .ok_or("The series index limit was reached")?;
    let total = chart.plots.iter().map(|p| p.series.len()).sum::<usize>();
    // A series a macro's chart gains takes the next uniqueId counter (dc-piw0.10 Q17).
    let issue = chart.drawing_id.is_some().then_some(chart.unique_next);
    let mut issued = false;
    let p = chart
        .plots
        .get_mut(plot)
        .ok_or("The chart plot is unavailable")?;
    series_can_change(p)?;
    let position = series
        .map(|index| {
            p.series
                .iter()
                .position(|s| s.index == index)
                .ok_or("The series changed; reopen its controls")
        })
        .transpose()?;
    if position.is_none() && total >= 255 {
        return Err("A chart can have at most 255 series (dc-zjsg)".into());
    }
    let mut changed = position.map(|i| p.series[i].clone()).unwrap_or_else(|| {
        issued = issue.is_some();
        // It is drawn as the series before it.
        let last = p.series.last();
        calc_doc_model::ChartSeries {
            index: next,
            unique_id: issue,
            smooth: last.is_some_and(|last| last.smooth),
            invert: last.is_some_and(|last| last.invert),
            marker: last.and_then(|last| last.marker.clone()).filter(|marker| marker.symbol.as_deref() == Some("none")),
            ..Default::default()
        }
    });
    let origin = CellKey::new(sheet, 1, 1).unwrap();
    let range = |text: &str, numeric: bool| range_data(host, origin, text, numeric, false);
    let source_data = |source: crate::ChartSeriesSource, numeric| match source {
        crate::ChartSeriesSource::Reference(text) => range(&text, numeric),
        crate::ChartSeriesSource::Literal(data) => {
            if data.formula.is_some()
                || data.cache.is_empty()
                || data.cache.len() > crate::validation::LIST_LIMIT
                || numeric && !data.numeric
                || data.cache.iter().flatten().any(|point| {
                    if data.numeric {
                        point != "#N/A" && !point.parse::<f64>().is_ok_and(f64::is_finite)
                    } else {
                        !valid_series_text(point)
                    }
                })
            {
                return Err("Unsupported chart series literal (dc-piw0)".into());
            }
            Ok(data)
        }
    };
    if let Some(text) = name {
        if !valid_series_text(&text) {
            return Err("The series name contains unsupported text or exceeds 32,767 UTF-16 units (dc-zjsg)".into());
        }
        changed.name = if text.is_empty() {
            None
        } else if text.starts_with('=') {
            // A name may stand in several cells.
            Some(range(&text, false)?)
        } else {
            Some(ChartData {
                cache: vec![Some(text)],
                ..Default::default()
            })
        };
    }
    if let Some(source) = categories {
        let next = match source {
            crate::ChartSeriesSource::Reference(text) if text.trim().is_empty() => None,
            source => {
                // X values may be texts, which then count 1, 2, 3 (Excel 16.0.20729).
                let texts = matches!(&source, crate::ChartSeriesSource::Literal(data) if !data.numeric);
                Some(source_data(source, matches!(p.kind.as_str(), "scatterChart" | "bubbleChart") && !texts)?)
            }
        };
        if next.as_ref().map(|data| &data.formula) != changed.categories.as_ref().map(|data| &data.formula) {
            changed.outer_levels = Vec::new();
        }
        changed.categories = next;
    }
    let no_values = values.is_none();
    if let Some(source) = values {
        changed.values = match source {
            // A macro may take the values away, `Values = ""`, and its new series has none (Excel 16.0.20729).
            crate::ChartSeriesSource::Literal(data) if data.formula.is_none() && data.cache.is_empty() => None,
            source => Some(source_data(source, true)?),
        };
    }
    if no_values && position.is_none() {
        return Err("Choose a values range for the new series (dc-zjsg)".into());
    }
    if p.kind == "bubbleChart" && changed.bubble_sizes.is_none() {
        changed.bubble_sizes = one_size(host, sheet, changed.values.as_ref());
    }
    let index = changed.index;
    if let Some(i) = position {
        p.series[i] = changed;
    } else {
        p.series.push(changed);
    }
    if issued {
        chart.unique_next += 1;
    }
    Ok(index)
}

/// The sizes of a bubble series. An empty text draws all bubbles in one size.
pub(crate) fn sizes_of_text(host: &HostState, sheet: SheetId, text: &str, values: Option<&ChartData>) -> Result<Option<ChartData>, String> {
    Ok(match source_of_text(text, true)? {
        None => one_size(host, sheet, values),
        Some(crate::ChartSeriesSource::Reference(text)) => Some(range_data(host, CellKey::new(sheet, 1, 1).unwrap(), &text, true, false)?),
        Some(crate::ChartSeriesSource::Literal(data)) => Some(data),
    })
}

/// The amounts of error bars that are written as a reference or as `{1,2}`, or none.
pub(crate) fn amounts_of_text(host: &HostState, sheet: SheetId, text: &str) -> Result<Option<ChartData>, String> {
    Ok(match source_of_text(text.strip_prefix('=').unwrap_or(text), true)? {
        None => None,
        Some(crate::ChartSeriesSource::Reference(text)) => Some(range_data(host, CellKey::new(sheet, 1, 1).unwrap(), &text, true, false)?),
        Some(crate::ChartSeriesSource::Literal(data)) => Some(data),
    })
}

/// A size of 1 for each value, as Excel writes for Y values without sizes beside them (dc-zjsg.6).
fn one_size(host: &HostState, sheet: SheetId, values: Option<&ChartData>) -> Option<ChartData> {
    let values = values?;
    let count = match &values.formula {
        None => values.cache.len(),
        Some(formula) => match host.resolve_reference_text(CellKey::new(sheet, 1, 1).unwrap(), formula) {
            crate::ReferenceTarget::Area(area) => area.row_count().max(area.column_count()) as usize,
            _ => values.cache.len().max(1),
        },
    };
    Some(ChartData { cache: vec![Some("1".into()); count], numeric: true, ..Default::default() })
}

/// The one cell that `=Sheet1!A1` names, as `Sheet1!$A$1`.
pub(crate) fn one_cell(host: &HostState, sheet: SheetId, formula: &str) -> Result<String, String> {
    Ok(range_data(host, CellKey::new(sheet, 1, 1).unwrap(), formula, false, true)
        .map_err(|_| "A title shows the text of one cell, as in =Sheet1!A1.")?.formula.unwrap_or_default())
}

/// The parts of `=SERIES(name, categories, values, order)`, split at the commas outside quotes and brackets.
pub(crate) fn series_arguments(formula: &str) -> Option<Vec<String>> {
    let text = formula.trim().strip_prefix('=')?.trim();
    let inner = text.get(..6).filter(|name| name.eq_ignore_ascii_case("SERIES")).and_then(|_| text[6..].trim().strip_prefix('('))?.strip_suffix(')')?;
    let (mut parts, mut depth, mut quote) = (vec![String::new()], 0_i32, None);
    for c in inner.chars() {
        match (quote, c) {
            (Some(open), _) if open == c => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '(' | '{') => depth += 1,
            (None, ')' | '}') => depth -= 1,
            (None, ',') if depth == 0 => {
                parts.push(String::new());
                continue;
            }
            _ => {}
        }
        parts.last_mut()?.push(c);
    }
    (quote.is_none() && depth == 0).then(|| parts.into_iter().map(|part| part.trim().to_owned()).collect())
}

/// A reference, or an array constant such as `{1,2,3}`, of a series formula.
pub(crate) fn source_of_text(text: &str, numbers: bool) -> Result<Option<crate::ChartSeriesSource>, String> {
    let bad = || "The reference is not valid. References for values and labels must be one row or one column of cells, or values between braces.".to_owned();
    if text.is_empty() {
        return Ok(None);
    }
    let Some(inner) = text.strip_prefix('{') else {
        return Ok(Some(crate::ChartSeriesSource::Reference(text.to_owned())));
    };
    let items = series_arguments(&format!("=SERIES({})", inner.strip_suffix('}').ok_or_else(bad)?)).ok_or_else(bad)?;
    let words = items.iter().any(|item| item.starts_with('"'));
    if words && numbers {
        return Err(bad());
    }
    let item = |text: &String| match text.strip_prefix('"').and_then(|text| text.strip_suffix('"')) {
        Some(text) => Ok(Some(text.replace("\"\"", "\""))),
        // `#N/A` in the place of a number is a point without one.
        None if numbers && text.eq_ignore_ascii_case("#N/A") => Ok(Some("#N/A".to_owned())),
        None if words || text.parse::<f64>().is_ok_and(f64::is_finite) => Ok(Some(text.clone())),
        None => Err(bad()),
    };
    let cache = items.iter().map(item).collect::<Result<Vec<_>, _>>()?;
    Ok(Some(crate::ChartSeriesSource::Literal(calc_doc_model::ChartData { cache, numeric: !words, ..Default::default() })))
}

/// The name that a `SERIES` formula gives, as [`put_series`] takes it: `="Words"` is the name itself.
pub(crate) fn name_of_text(text: &str) -> Result<String, String> {
    match text.strip_prefix('"').and_then(|text| text.strip_suffix('"')) {
        Some(words) if words.starts_with('=') => Err("The name of a series cannot begin with an equals sign.".into()),
        Some(words) => Ok(words.replace("\"\"", "\"")),
        None if text.is_empty() => Ok(String::new()),
        None => Ok(format!("={text}")),
    }
}

fn valid_series_text(text: &str) -> bool {
    text.encode_utf16().count() <= 32767
        && !text.chars().any(|c| {
            (c < ' ' && !matches!(c, '\t' | '\n' | '\r')) || matches!(c, '\u{fffe}' | '\u{ffff}')
        })
}

/// 10 to a whole power, as the nearest binary number: `powi` and the system's `pow` may miss it by a last bit.
pub(crate) fn power_of_ten(power: i32) -> f64 {
    format!("1e{power}").parse().unwrap_or(f64::NAN)
}

/// A whole power of the base of a logarithmic axis.
fn power_of(base: f64, power: i32) -> f64 {
    if base == 10.0 { power_of_ten(power) } else { libm::pow(base, f64::from(power)) }
}

/// The whole powers of `base` at or below `value` and at or above it. The quotient of two logarithms alone can fall
/// short: ln(1000) / ln(10) is below 3.
fn powers_around(value: f64, base: f64) -> (f64, f64) {
    let near = (libm::log(value) / libm::log(base)).floor() as i32;
    let below = [near + 1, near].into_iter().find(|k| power_of(base, *k) <= value).unwrap_or(near - 1);
    let low = power_of(base, below);
    (low, if low == value { low } else { power_of(base, below + 1) })
}

/// Return automatic linear bounds and major tick spacing as `(minimum, maximum, step)`.
pub fn axis(low: f64, high: f64) -> (f64, f64, f64) {
    let (mut low, mut high) = (low.min(0.0), high.max(0.0));
    if !(low.is_finite() && high.is_finite()) || high - low <= 0.0 {
        low = low.min(0.0);
        high = low + 1.0;
    }
    let raw = (high - low) / 8.0;
    let power = power_of_ten(libm::log10(raw).floor() as i32);
    let step = [1.0, 2.0, 5.0, 10.0]
        .iter()
        .map(|m| m * power)
        .find(|s| *s >= raw)
        .unwrap_or(10.0 * power);
    let room = (high - low) / 20.0;
    let min = if low < 0.0 {
        ((low - room) / step).floor() * step
    } else {
        0.0
    };
    let max = if high > 0.0 {
        ((high + room) / step).ceil() * step
    } else {
        0.0
    };
    (min, max, step)
}

/// How an automatic value axis of one plot is fitted (dc-zjsg.13): how many major intervals it aims at, and whether
/// its top is padded past the highest value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisFit {
    /// The major unit is the smallest 1, 2 or 5 times a power of ten that is at least the axis' span over this.
    pub intervals: f64,
    /// Whether the maximum has room past the highest value (a twentieth of the values' range); a radar's has none.
    pub pad_maximum: bool,
    /// The room both ends have for the largest bubble, as a share of the values' range.
    pub bubble_room: Option<f64>,
}

impl AxisFit {
    /// The fit of a plot of `kind` in a chart `size` points across and high whose value axis labels are `font`
    /// points, as Excel 16.0 fits them (lane ww4's 145 readings, 2026-11-22;
    /// docs/plan/windows-evidence/ww4-chart-axis): a column, line, area or stock chart's vertical axis aims at
    /// one interval per one and a half label sizes of the chart's height less 38 pt, at most 10.1 (10 to 10.2 by the
    /// charts of docs/research/charts-2026-12-23, 7c and r3d; the rest is fitted to charts
    /// 100 to 360 pt high with labels of 10, 12 and 16 pt; every reading's window is met, the narrowest by about 1%,
    /// so the constants are pinned only that closely); a radar's at 7.25 (measured at 360 x 216 pt). A bar chart's horizontal axis aims at a whole number of
    /// intervals, at most 10: one per 4.14 label sizes of `size`'s width, which leaves out a legend beside the plot
    /// (15 charts 200 to 720 pt wide with labels of 9, 10 and 14 pt on 23 December 2026: 4.0 to 4.29 meets them all;
    /// height, number format and data table count for nothing). Other kinds, and a chart of unknown size, keep 8.
    pub fn for_plot(kind: &ChartKind, size: Option<(f64, f64)>, font: f64) -> AxisFit {
        let intervals = match (kind, size) {
            (ChartKind::Bar, Some((width, _))) => (width / (4.14 * font)).floor().clamp(1.0, 10.0),
            (ChartKind::Radar, _) => 7.25,
            (ChartKind::Column | ChartKind::Line | ChartKind::Area | ChartKind::Stock, Some((_, height))) => {
                ((height - 38.0) / (1.5 * font)).clamp(1.0, 10.1)
            }
            _ => 8.0,
        };
        AxisFit {
            intervals,
            pad_maximum: *kind != ChartKind::Radar,
            bubble_room: None,
        }
    }

    /// The fit of an axis of a bubble plot. Excel 16.0.20625 (24 pairs of axes of 23 December 2026, dc-zjsg.6): both
    /// axes have the same room at each end, 15 % to 16.7 % of the range at a bubble scale of 100 % and in proportion
    /// at 50, 200 and 300 %. The horizontal axis of the default chart, 360 points wide, aims at 8.4 to 9.7 intervals.
    fn for_bubbles(size: Option<(f64, f64)>, font: f64, bubble_scale: f64, across: bool) -> AxisFit {
        let fit = AxisFit::for_plot(&ChartKind::Line, size, font);
        AxisFit {
            intervals: if across { 9.0 } else { fit.intervals },
            bubble_room: Some(0.16 * bubble_scale / 100.),
            ..fit
        }
    }
}

/// Automatic bounds and major unit `(minimum, maximum, step)` of a linear value axis over values from `low` to
/// `high`, as Excel 16.0 sets them (ww4's readings, dc-zjsg.13). The axis starts at zero unless the values are all
/// on one side of it and the nearer end is at least five sixths of the farther (83.34..100 leaves zero, 9..14 does
/// not): then that side extends by half the values' range (90..100 from 85, -100..-90 to -85). The far side has a
/// twentieth of the range of room (none on a radar), and both ends are rounded out to the major unit. All-zero
/// values give 0 to 1.
pub fn fitted_axis(low: f64, high: f64, fit: AxisFit) -> (f64, f64, f64) {
    if !(low.is_finite() && high.is_finite()) || low > high {
        return axis(low, high);
    }
    let range = high - low;
    let room = if fit.pad_maximum { range / 20.0 } else { 0.0 };
    let (bottom, top) = if low == 0.0 && high == 0.0 {
        (0.0, 1.0)
    } else if let Some(share) = fit.bubble_room {
        // Values on one side of zero start at zero as other values do, unless the bubbles reach past it.
        let from_zero = |near: f64, far: f64| range == 0.0 || near < far * 5.0 / 6.0;
        if low >= 0.0 && from_zero(low, high) {
            ((low - high * share).min(0.0), high * (1.0 + share))
        } else if high <= 0.0 && from_zero(-high, -low) {
            (low * (1.0 + share), (high - low * share).max(0.0))
        } else {
            (low - range * share, high + range * share)
        }
    } else if low >= 0.0 && range > 0.0 && low >= high * 5.0 / 6.0 {
        (low - range / 2.0, high + room)
    } else if high <= 0.0 && range > 0.0 && high <= low * 5.0 / 6.0 {
        (low - range / 20.0, high + range / 2.0)
    } else {
        (
            if low < 0.0 { low - range / 20.0 } else { 0.0 },
            if high > 0.0 { high + room } else { 0.0 },
        )
    };
    if !(top - bottom).is_finite() || top - bottom <= 0.0 {
        return axis(low, high);
    }
    // The unit as m x 10^e, so that bounds are whole multiples written as m*n/10^-e (98.4, not 492*0.2).
    let raw = (top - bottom) / fit.intervals.max(1.0);
    let mut exponent = libm::log10(raw).floor() as i32;
    let unit = |m: f64, e: i32| {
        if e < 0 {
            m / power_of_ten(-e)
        } else {
            m * power_of_ten(e)
        }
    };
    let mut factor = 10.0;
    for m in [1.0, 2.0, 5.0, 10.0] {
        if unit(m, exponent) >= raw * (1.0 - 1e-12) {
            factor = m;
            break;
        }
    }
    if factor == 10.0 {
        factor = 1.0;
        exponent += 1;
    }
    let step = unit(factor, exponent);
    let multiple = |n: f64| unit(n * factor, exponent);
    let minimum = if bottom == 0.0 {
        0.0
    } else {
        multiple((bottom / step + 1e-9).floor())
    };
    let maximum = if top == 0.0 {
        0.0
    } else {
        multiple((top / step - 1e-9).ceil())
    };
    (minimum, maximum, step)
}

/// A validated value scale shared by command validation and chart drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChartScale {
    /// Lower numeric bound.
    pub minimum: f64,
    /// Upper numeric bound.
    pub maximum: f64,
    /// Major tick spacing on a linear axis or the base on a logarithmic axis.
    pub step: f64,
    /// Whether increasing values run in the reverse display direction.
    pub reversed: bool,
    /// Logarithmic base, or `None` for a linear axis.
    pub log_base: Option<f64>,
}

/// Build a scale from the data extent and any authored axis overrides.
///
/// Invalid bounds or spacing return an error.
///
/// ```
/// use calc_host::chart::chart_scale;
///
/// let scale = chart_scale(2.0, 18.0, None).unwrap();
/// assert_eq!(scale.minimum, 0.0);
/// assert!(scale.maximum >= 18.0);
/// assert_eq!(scale.position(scale.maximum), Some(1.0));
/// assert_eq!(scale.ticks().first(), Some(&scale.minimum));
/// ```
pub fn chart_scale(
    low: f64,
    high: f64,
    properties: Option<&calc_doc_model::ChartAxis>,
) -> Result<ChartScale, String> {
    fitted_scale(low, high, properties, None)
}

/// [`chart_scale`] with the automatic bounds and unit of [`fitted_axis`] where `fit` is given (dc-zjsg.13).
pub fn fitted_scale(
    low: f64,
    high: f64,
    properties: Option<&calc_doc_model::ChartAxis>,
    fit: Option<AxisFit>,
) -> Result<ChartScale, String> {
    if let Some(axis) = properties.filter(|a| a.log_base.is_some()) {
        return logarithmic_scale(low, high, axis);
    }
    if !low.is_finite() || !high.is_finite() || !(high.max(0.) - low.min(0.)).is_finite() {
        return Err("This chart's values exceed the supported linear axis range".into());
    }
    let (automatic_min, automatic_max, automatic_step) = match fit {
        Some(fit) => fitted_axis(low, high, fit),
        None => axis(low, high),
    };
    let read = |value: Option<&str>| -> Result<Option<f64>, String> {
        value
            .map(|s| {
                s.parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite())
                    .ok_or_else(|| "Use finite numbers for axis bounds and units".into())
            })
            .transpose()
    };
    let minimum = read(properties.and_then(|a| a.minimum.as_deref()))?;
    let maximum = read(properties.and_then(|a| a.maximum.as_deref()))?;
    let unit = read(properties.and_then(|a| a.major_unit.as_deref()))?;
    let mut min = minimum.unwrap_or(automatic_min);
    let mut max = maximum.unwrap_or(automatic_max);
    let automatic_span = automatic_max - automatic_min;
    if minimum.is_none() && min >= max {
        min = max - automatic_span;
    }
    if maximum.is_none() && max <= min {
        // A lowest value of 3 above all values makes an axis to 6 (Excel 16.0.20729).
        max = min + if min > 0. { min } else { automatic_span };
    }
    let span = max - min;
    if !span.is_finite() || span <= 0. {
        return Err("The axis maximum must be greater than its minimum".into());
    }
    if [low, high, 0.]
        .into_iter()
        .any(|v| !(((v - min) / span) * 1_000_000.).is_finite())
    {
        return Err("The fixed bounds are too narrow for this chart's values".into());
    }
    let step = if let Some(unit) = unit {
        unit
    } else if minimum.is_none() && maximum.is_none() {
        automatic_step
    } else {
        let raw = span / fit.map_or(8., |f| f.intervals.max(1.));
        let power = power_of_ten(libm::log10(raw).floor() as i32);
        [1., 2., 5., 10.]
            .into_iter()
            .map(|m| m * power)
            .find(|s| *s >= raw)
            .unwrap_or(10. * power)
    };
    if !step.is_finite() || step <= 0. || span / step > 1000. {
        return Err("Use a positive major unit that produces at most 1,000 intervals".into());
    }
    Ok(ChartScale {
        minimum: min,
        maximum: max,
        step,
        reversed: properties.is_some_and(|a| a.reversed),
        log_base: None,
    })
}

impl ChartScale {
    /// Normalized axis coordinate, with nonpositive logarithmic values omitted.
    pub fn position(self, value: f64) -> Option<f64> {
        let (v, min, max) = if self.log_base.is_some() {
            if value <= 0. || !value.is_finite() {
                return None;
            }
            (libm::log(value), libm::log(self.minimum), libm::log(self.maximum))
        } else {
            (value, self.minimum, self.maximum)
        };
        let t = (v - min) / (max - min);
        t.is_finite()
            .then_some(if self.reversed { 1. - t } else { t })
    }
    /// Return major tick values in ascending numeric order.
    pub fn ticks(self) -> Vec<f64> {
        if let Some(base) = self.log_base {
            let log = libm::log(base);
            let first = (libm::log(self.minimum) / log - 1e-12).ceil() as i32;
            let last = (libm::log(self.maximum) / log + 1e-12).floor() as i32;
            let values = (first..=last)
                .take(1001)
                .map(|k| power_of(base, k))
                .filter(|v| {
                    v.is_finite()
                        && *v > 0.
                        && *v >= self.minimum * (1. - 1e-12)
                        && *v <= self.maximum * (1. + 1e-12)
                })
                .collect::<Vec<_>>();
            if values.is_empty() {
                vec![self.minimum, self.maximum]
            } else {
                values
            }
        } else {
            (0..=(((self.maximum - self.minimum) / self.step + 1e-9).floor() as usize).min(1000))
                .map(|k| {
                    let way = k as f64 * self.step;
                    let tick = self.minimum + way;
                    // -0.6 and three steps of 0.2 miss zero by the last bit. The minimum is what it is.
                    if k > 0 && tick.abs() < (self.minimum.abs() + way) * 1e-14 { 0. } else { tick }
                })
                .collect()
        }
    }
}

fn logarithmic_scale(
    low: f64,
    high: f64,
    axis: &calc_doc_model::ChartAxis,
) -> Result<ChartScale, String> {
    let base = axis
        .log_base
        .as_deref()
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite() && (2. ..=1000.).contains(v))
        .ok_or("Use a logarithmic base from 2 to 1,000")?;
    if low <= 0. || !low.is_finite() || !high.is_finite() || high < low {
        return Err("A logarithmic axis needs positive data values".into());
    }
    let bound = |v: Option<&str>| -> Result<Option<f64>, String> {
        v.map(|v| {
            v.parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && *v > 0.)
                .ok_or_else(|| "Logarithmic bounds must be positive finite numbers".into())
        })
        .transpose()
    };
    let minimum = bound(axis.minimum.as_deref())?;
    let maximum = bound(axis.maximum.as_deref())?;
    let log = libm::log(base);
    let auto_min = powers_around(low, base).0;
    let auto_max = powers_around(high, base).1;
    let mut min = minimum.unwrap_or(if auto_min > 0. && auto_min.is_finite() {
        auto_min
    } else {
        low
    });
    let mut max = maximum.unwrap_or(if auto_max > 0. && auto_max.is_finite() {
        auto_max
    } else {
        high
    });
    if maximum.is_none() && max <= min {
        max = (min * base).min(f64::MAX);
    }
    if minimum.is_none() && min >= max {
        min = max / base;
    }
    let intervals = (libm::log(max) - libm::log(min)) / log;
    if !min.is_finite()
        || min <= 0.
        || !max.is_finite()
        || max <= min
        || !intervals.is_finite()
        || intervals <= 0.
        || intervals > 1000.
    {
        return Err("Use positive logarithmic bounds with at most 1,000 intervals".into());
    }
    Ok(ChartScale {
        minimum: min,
        maximum: max,
        step: base,
        reversed: axis.reversed,
        log_base: Some(base),
    })
}

/// What a percent-stacked plot's values are shares of: each category's sum of absolute values. One for other plots.
pub fn stack_totals(plot: &PlotView) -> Vec<f64> {
    let count = plot.series.iter().map(|s| s.values.len()).max().unwrap_or(0);
    (0..count)
        .map(|j| {
            let total: f64 = plot.series.iter().filter_map(|s| s.values.get(j).copied().flatten()).map(f64::abs).sum();
            if plot.percent && total > 0. && total.is_finite() { total } else { 1. }
        })
        .collect()
}

/// The size in points of a marker that states none, on a line this many points wide: Excel's 6, 7, 9 and 12 for lines
/// of 1.5, 2.25, 3 and 4.72 points.
fn automatic_marker(line: f64) -> f64 {
    (line * 2. + 2.5).round().clamp(2., 72.)
}

/// The color Excel gives the automatic series or point `index` of `count`: the accents, round after round from darker to
/// lighter. Fewer than six are the accents themselves; six are already shaded. The rule fits its colors for 3, 6, 7 and
/// 12 series (docs/research/charts-2026-12-23, second set, 4; dc-qmzzl), and is ASSUMED for more, and for points.
pub fn automatic_colour(accents: &[String], index: usize, count: usize) -> String {
    let Some(accent) = accents.get(index % accents.len().max(1)) else {
        return "000000".into();
    };
    let rounds = count.max(index.saturating_add(1)) / accents.len() + 2;
    let step = 1.4 * (index / accents.len() + 1) as f64 / rounds as f64 - 0.7;
    // Whole percents, towards the darker for a shade and the lighter for a tint: 76.67 is a shade of 76 or a tint of 77.
    let share = (1. - step.abs()) * 100.;
    let modifier = match step {
        _ if step.abs() < 1e-9 => return accent.clone(),
        _ if step < 0. => ("shade".to_owned(), (share + 1e-9).floor() as i64 * 1_000),
        _ => ("tint".to_owned(), (share - 1e-9).ceil() as i64 * 1_000),
    };
    match u32::from_str_radix(accent, 16) {
        Ok(rgb) => format!("{:06X}", crate::shape_colour::modify(rgb, &[modifier]).rgb),
        Err(_) => accent.clone(),
    }
}

/// Where a series' error bars reach at each point, in value units (`low`, `high`, and the value they are drawn
/// about), as Excel computes them (dc-zjsg.6): a fixed amount, a percentage of the value, a number of standard
/// deviations (n - 1) about the series' mean, or the standard error, sqrt(sum of (y - mean)^2 / (n (n - 1))) (Excel-measured), or a
/// custom amount per point (its `plus` and `minus` values, as the host evaluated them into their caches; a side
/// without values reaches no further than the point, and a list whose length is not the series' is not drawn, since
/// what Excel draws for it is not measured); plus, minus or both.
pub fn error_extents(e: &calc_doc_model::ChartErrorBars, values: &[Option<f64>]) -> Vec<Option<(f64, f64, f64)>> {
    let amount = e.value.as_deref().and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(match e.value_type.as_deref() {
        Some("percentage") => 5.0,
        Some("stdDev") => 1.0,
        _ => 1.0,
    });
    let present: Vec<f64> = values.iter().flatten().copied().filter(|v| v.is_finite()).collect();
    let n = present.len() as f64;
    let mean = present.iter().sum::<f64>() / n.max(1.0);
    let deviation = if n > 1.0 { (present.iter().map(|v| (v - mean).whole_power(2)).sum::<f64>() / (n - 1.0)).sqrt() } else { 0.0 };
    // Measured in Excel (dw2 Windows item 8): the deviations from the mean, not the raw values.
    let standard_error = if n > 1.0 { (present.iter().map(|v| (v - mean).whole_power(2)).sum::<f64>() / (n * (n - 1.0))).sqrt() } else { 0.0 };
    let custom = |cache: Option<&Vec<Option<String>>>| -> Option<Vec<Option<f64>>> {
        cache.map(|c| c.iter().map(|p| p.as_deref().and_then(|t| t.trim().parse::<f64>().ok()).filter(|v| v.is_finite())).collect())
    };
    let (plus, minus) = (custom(e.plus.as_ref().map(|d| &d.cache)), custom(e.minus.as_ref().map(|d| &d.cache)));
    let fits = |amounts: &Option<Vec<Option<f64>>>| amounts.as_ref().is_none_or(|a| a.len() == values.len());
    let custom_drawn = (plus.is_some() || minus.is_some()) && fits(&plus) && fits(&minus);
    values
        .iter()
        .enumerate()
        .map(|(j, v)| {
            let v = (*v).filter(|v| v.is_finite())?;
            let (centre, reach) = match e.value_type.as_deref() {
                Some("cust") => {
                    if !custom_drawn {
                        return None;
                    }
                    let up = plus.as_ref().and_then(|a| a[j]).unwrap_or(0.0);
                    let down = minus.as_ref().and_then(|a| a[j]).unwrap_or(0.0);
                    return Some(match e.kind.as_deref() {
                        Some("plus") => (v, v + up, v),
                        Some("minus") => (v - down, v, v),
                        _ => (v - down, v + up, v),
                    });
                }
                Some("percentage") => (v, v.abs() * amount / 100.0),
                Some("stdDev") => (mean, deviation * amount),
                Some("stdErr") => (v, standard_error),
                _ => (v, amount),
            };
            Some(match e.kind.as_deref() {
                Some("plus") => (centre, centre + reach, centre),
                Some("minus") => (centre - reach, centre, centre),
                _ => (centre - reach, centre + reach, centre),
            })
        })
        .collect()
}

/// The low and high end of an error bar at each point of series `i` of a category plot, on the value axis. In a stack
/// they stand at the end of the series' own part; one of standard deviations is centred on the mean of the stacked
/// heights up to that series and as long as their deviation (docs/research/charts-2026-12-23, r3a, r3b). That of a
/// standard error is ASSUMED to keep the series' own values. A plot of shares has none here.
pub fn stacked_error_extents(plot: &PlotView, i: usize, bars: &calc_doc_model::ChartErrorBars) -> Vec<Option<(f64, f64)>> {
    let series = &plot.series[i];
    if plot.percent {
        return Vec::new();
    }
    if !plot.stacked {
        return error_extents(bars, &series.values).into_iter().map(|extent| extent.map(|(low, high, _)| (low, high))).collect();
    }
    let columns = matches!(plot.kind, ChartKind::Column | ChartKind::Bar);
    // What lies under the part of the series: in columns that of its own sign.
    let under: Vec<f64> = series.values.iter().enumerate().map(|(j, own)| {
        let own = own.unwrap_or(0.);
        plot.series[..i].iter().filter_map(|series| series.values.get(j).copied().flatten())
            .filter(|value| !columns || (*value < 0.) == (own < 0.)).sum()
    }).collect();
    if bars.value_type.as_deref() == Some("stdDev") {
        let heights: Vec<Option<f64>> = series.values.iter().zip(&under).map(|(own, under)| own.map(|own| own + under)).collect();
        return error_extents(bars, &heights).into_iter().map(|extent| extent.map(|(low, high, _)| (low, high))).collect();
    }
    error_extents(bars, &series.values).into_iter().zip(under)
        .map(|(extent, under)| extent.map(|(low, high, _)| (low + under, high + under))).collect()
}

/// The value extent of a category plot, including separate positive/negative stacks.
pub fn plot_value_range(plot: &PlotView) -> (f64, f64) {
    let (mut low, mut high) = (0f64, 0f64);
    if plot.stacked {
        let count = plot
            .series
            .iter()
            .map(|s| s.values.len())
            .max()
            .unwrap_or(0);
        let totals = stack_totals(plot);
        for j in 0..count {
            let (mut up, mut down) = (0f64, 0f64);
            // Columns and bars go up and down from zero; the lines and areas of a stack each start from the one below.
            let running = matches!(plot.kind, ChartKind::Line | ChartKind::Area);
            let mut top = 0.;
            for s in &plot.series {
                let v = s.values.get(j).copied().flatten().unwrap_or(0.) / totals[j];
                top += v;
                if running {
                    (up, down) = (up.max(top), down.min(top));
                } else if v >= 0. {
                    up += v
                } else {
                    down += v
                }
            }
            low = low.min(down);
            high = high.max(up);
        }
    } else {
        for v in plot.series.iter().flat_map(|s| s.values.iter().flatten()) {
            low = low.min(*v);
            high = high.max(*v);
        }
    }
    (low, high)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_axis(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    id: u32,
    minimum: Option<String>,
    maximum: Option<String>,
    major_unit: Option<String>,
    reversed: bool,
) -> Result<Vec<crate::CellEdit>, String> {
    prepare_properties(host, sheet, revision, part, None, false, None)?;
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let chart = charts
        .iter_mut()
        .find(|c| c.part == part)
        .ok_or("The chart is unavailable")?;
    check_axes_for_edit(host, sheet, part)?;
    if chart.axes.iter().filter(|a| a.id == id).count() != 1 {
        return Err("The axis identity changed; reopen its controls (dc-zjsg)".into());
    }
    value_axes(
        &chart.axes,
        &chart.plots[0].axis_ids,
        chart.plots[0].kind == "scatterChart",
    )
    .map_err(|e| format!("{e} (dc-zjsg)"))?;
    let axis = chart
        .axes
        .iter_mut()
        .find(|a| a.id == id && a.kind == "valAx")
        .ok_or("Choose a value axis (dc-zjsg)")?;
    let canonical = |value: Option<String>| -> Result<Option<String>, String> {
        value
            .filter(|s| !s.trim().is_empty())
            .map(|s| {
                s.trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite())
                    .map(|n| n.to_string())
                    .ok_or_else(|| "Use finite numeric axis bounds and units (dc-zjsg)".into())
            })
            .transpose()
    };
    axis.minimum = canonical(minimum)?;
    axis.maximum = canonical(maximum)?;
    axis.major_unit = canonical(major_unit)?;
    axis.reversed = reversed;
    validate_axis_view(host, sheet, part, axis).map_err(|e| format!("{e} (dc-zjsg)"))?;
    host.loaded()
        .check_chart_properties(sheet, chart)
        .map_err(|e| e.to_string())?;
    if charts == host.model().definitions().charts(sheet) {
        return Ok(Vec::new());
    }
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}

/// Report whether the plot axis references account for every chart axis and the chart axis IDs are unique.
pub fn axes_associated(chart: &ChartView) -> bool {
    let actual = chart
        .axes
        .iter()
        .map(|a| a.id)
        .collect::<std::collections::BTreeSet<_>>();
    let used = chart
        .plots
        .iter()
        .flat_map(|p| p.axis_ids.iter().copied())
        .collect::<std::collections::BTreeSet<_>>();
    actual.len() == chart.axes.len() && actual == used
}
fn check_axes_for_edit(host: &HostState, sheet: SheetId, part: &str) -> Result<(), String> {
    let view = host
        .chart_view_by_part(sheet, part, false)
        .ok_or("The chart is unavailable")?;
    if !axes_associated(&view) || (view.plots.len() != 1 && !combination_supported(&view)) {
        return Err(
            "Editing unassociated axes or this combination is not modelled (dc-zjsg)".into(),
        );
    }
    Ok(())
}
/// Report whether the chart uses a supported combination of plots and axis pairs.
pub fn combination_supported(chart: &ChartView) -> bool {
    if !axes_associated(chart) {
        return false;
    }
    if !(2..=3).contains(&chart.plots.len())
        || chart
            .plots
            .iter()
            .enumerate()
            .any(|(i, p)| chart.plots[..i].iter().any(|before| before.kind == p.kind))
        || chart.plots.iter().any(|p| {
            !matches!(
                p.kind,
                ChartKind::Column | ChartKind::Line | ChartKind::Area
            ) || p.percent
                || p.series.is_empty()
        })
    {
        return false;
    }
    if !matches!(chart.axes.len(), 2 | 4) {
        return false;
    }
    let Ok(pairs) = chart
        .plots
        .iter()
        .map(|p| value_axes(&chart.axes, &p.axis_ids, false))
        .collect::<Result<Vec<_>, _>>()
    else {
        return false;
    };
    // Excel writes a combination as area, bar, line, so the plot on the primary axes is not always first.
    if !pairs
        .iter()
        .any(|pair| pair[0].position.as_deref() == Some("l"))
    {
        return false;
    }
    let mut sides = std::collections::BTreeMap::new();
    for pair in pairs {
        let Some(side @ ("l" | "r")) = pair[0].position.as_deref() else {
            return false;
        };
        if sides
            .insert(side, pair[0].id)
            .is_some_and(|id| id != pair[0].id)
        {
            return false;
        }
    }
    sides.len() == chart.axes.len() / 2
}
/// What the axis of a chart without a value shows: the same as a chart of nothing and one, which is up to 1.2 (Excel
/// 16.0.20729).
const NO_VALUES: (f64, f64) = (0., 1.);

/// Plots sharing a value axis share its data extent as well as its authored properties.
pub fn category_scale(chart: &ChartView, plot: &PlotView) -> Result<ChartScale, String> {
    if !axes_associated(chart) {
        return Err("Unassociated chart axes are preserved but not drawn here (dc-zjsg)".into());
    }
    let axes = value_axes(&chart.axes, &plot.axis_ids, false)?;
    let axis = axes[0];
    let log = axis.log_base.is_some();
    let mut extent: Option<(f64, f64)> = None;
    let sharing = || chart.plots.iter().filter(|p| p.axis_ids.contains(&axis.id));
    for p in sharing() {
        // A linear axis fits the values themselves (an unstacked plot's need not reach zero); a stack runs from zero.
        let range = if log || p.stacked {
            Some(plot_scale_range(p, log)?)
        } else {
            plot_data_extent(p)
        };
        // There is room for the error bars: 45 and a fifth of 18 make an axis to 60 (r3d).
        let range = if log {
            range
        } else {
            (0..p.series.len())
                .flat_map(|i| p.series[i].error_bars.iter().filter(|bars| bars.direction.as_deref() != Some("x")).map(move |bars| (i, bars)))
                .flat_map(|(i, bars)| stacked_error_extents(p, i, bars))
                .flatten()
                .fold(range, |range, (low, high)| Some(range.map_or((low, high), |(a, b)| (a.min(low), b.max(high)))))
        };
        let Some((low, high)) = range else { continue };
        if log && low <= 0. {
            continue;
        }
        extent = Some(extent.map_or((low, high), |(a, b)| (a.min(low), b.max(high))));
    }
    let (low, high) = extent.unwrap_or(NO_VALUES);
    let font = axis_font(chart, axis.id);
    let kind = sharing().next().map_or(&plot.kind, |p| &p.kind);
    fitted_scale(
        low,
        high,
        Some(axis),
        // Shares end at 100%: no room is left past them.
        Some({
            let shares = sharing().any(|p| p.percent);
            let fit = AxisFit::for_plot(kind, chart.size.map(|(width, height)| (width - legend_room(chart), height)), font);
            AxisFit {
                bubble_room: None,
                pad_maximum: *kind != ChartKind::Radar && !shares,
                intervals: fit.intervals,
            }
        }),
    )
}

/// About how many points of a chart's width a legend beside its plot takes: its longest name, its key and the space
/// around them.
fn legend_room(chart: &ChartView) -> f64 {
    if chart.legend_over || !matches!(chart.legend.as_deref(), Some(position) if !matches!(position, "t" | "b")) {
        return 0.;
    }
    let size = chart.element_text.get("legend").and_then(|text| text.size).or(chart.text_style.size)
        .filter(|n| (100..=40900).contains(n)).map_or(10., |n| f64::from(n) / 100.);
    let longest = chart.plots.iter().flat_map(|plot| &plot.series).map(|series| series.name.chars().count()).max().unwrap_or(0);
    longest as f64 * size * 0.55 + 25.
}

/// The size in points of an axis' labels.
fn axis_font(chart: &ChartView, axis: u32) -> f64 {
    chart
        .element_text
        .get(&format!("axis:{axis}"))
        .and_then(|t| t.size)
        .or(chart.text_style.size)
        .filter(|n| (100..=40900).contains(n))
        .map_or(10., |n| f64::from(n) / 100.)
}

/// The scale of the value axis `axis` over the points of the scatter and bubble plots on it. A scatter's is fitted to
/// the chart's height as a line's is.
pub fn scatter_scale(chart: &ChartView, plots: &[&PlotView], axis: &ChartAxis) -> Result<ChartScale, String> {
    let log = axis.log_base.is_some();
    if let [plot] = plots && plot.kind == ChartKind::Bubble && !log {
        return bubble_scale(chart, plot, axis, false);
    }
    if log || plots.iter().any(|plot| plot.kind != ChartKind::Scatter) {
        let (low, high) = plots
            .iter()
            .map(|plot| scatter_scale_ranges(plot, false, log).1)
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            .unwrap_or((0., 0.));
        return chart_scale(low, high, Some(axis));
    }
    let (low, high) = plots
        .iter()
        .flat_map(|plot| &plot.series)
        .flat_map(|series| scatter_x_values(series).into_iter().zip(&series.values).filter_map(|(x, y)| x.and(*y)))
        .filter(|y| y.is_finite())
        .map(|y| (y, y))
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        .unwrap_or(NO_VALUES);
    let fit = AxisFit::for_plot(&ChartKind::Line, chart.size, axis_font(chart, axis.id));
    fitted_scale(low, high, Some(axis), Some(fit))
}

/// The lowest and highest values an unstacked plot draws, `None` without any (dc-zjsg.13).
pub fn plot_data_extent(plot: &PlotView) -> Option<(f64, f64)> {
    plot.series
        .iter()
        .flat_map(|s| s.values.iter().flatten().copied())
        .filter(|v| v.is_finite())
        .fold(None, |e, v| {
            Some(e.map_or((v, v), |(a, b): (f64, f64)| (a.min(v), b.max(v))))
        })
}

/// Positive extents exclude values that cannot be represented on a logarithmic axis.
pub fn plot_scale_range(plot: &PlotView, log: bool) -> Result<(f64, f64), String> {
    if !log {
        return Ok(plot_value_range(plot));
    }
    if plot.stacked {
        return Err(
            "Logarithmic stacked plots are preserved but not drawn or edited here (dc-zjsg)".into(),
        );
    }
    Ok(positive_range(
        plot.series
            .iter()
            .flat_map(|s| s.values.iter().flatten().copied()),
    ))
}
fn positive_range(values: impl Iterator<Item = f64>) -> (f64, f64) {
    let mut range: Option<(f64, f64)> = None;
    for v in values.filter(|v| v.is_finite() && *v > 0.) {
        range = Some(range.map_or((v, v), |(a, b)| (a.min(v), b.max(v))));
    }
    range.unwrap_or((0., 0.))
}
/// Return the X and Y extents of paired scatter points, excluding nonpositive coordinates on logarithmic axes.
pub fn scatter_scale_ranges(plot: &PlotView, xlog: bool, ylog: bool) -> ((f64, f64), (f64, f64)) {
    if !xlog && !ylog {
        return scatter_ranges(plot);
    }
    let points = plot
        .series
        .iter()
        .flat_map(|s| {
            scatter_x_values(s)
                .into_iter()
                .zip(&s.values)
                .filter_map(|(x, y)| x.zip(*y))
        })
        .filter(|(x, y)| (!xlog || *x > 0.) && (!ylog || *y > 0.))
        .collect::<Vec<_>>();
    let extent = |x: bool, log: bool| {
        let values = points.iter().map(|(a, b)| if x { *a } else { *b });
        if log {
            positive_range(values)
        } else {
            values.fold((0f64, 0f64), |(a, b), v| (a.min(v), b.max(v)))
        }
    };
    (extent(true, xlog), extent(false, ylog))
}
pub(crate) fn validate_axis_view(
    host: &HostState,
    sheet: SheetId,
    part: &str,
    axis: &calc_doc_model::ChartAxis,
) -> Result<(), String> {
    axis_view_scale(host, sheet, part, axis).map(|_| ())
}

/// The scale the renderer draws for `axis` of the chart `part` on `sheet` (the automatic one where
/// the axis leaves a setting automatic): what Excel's `Axis.MinimumScale` reads (dc-oxh8w.13).
pub fn axis_scale(
    host: &HostState,
    sheet: SheetId,
    part: &str,
    axis_id: u32,
) -> Result<ChartScale, String> {
    let view = view_with_axes(host, sheet, part)?;
    let axis = view
        .axes
        .iter()
        .find(|a| a.id == axis_id)
        .ok_or("The axis is unavailable")?
        .clone();
    axis_view_scale(host, sheet, part, &axis)
}

/// The chart `part`, hidden or not, also where none of its series can be drawn now: its axes are there all the same.
fn view_with_axes(host: &HostState, sheet: SheetId, part: &str) -> Result<ChartView, String> {
    let view = host.chart_view_by_part(sheet, part, false).or_else(|| host.chart_view_by_part(sheet, part, true));
    view.ok_or_else(|| "The chart cannot be read".into())
}

fn axis_view_scale(
    host: &HostState,
    sheet: SheetId,
    part: &str,
    axis: &calc_doc_model::ChartAxis,
) -> Result<ChartScale, String> {
    let mut view = view_with_axes(host, sheet, part)?;
    *view
        .axes
        .iter_mut()
        .find(|a| a.id == axis.id)
        .ok_or("The axis is unavailable")? = axis.clone();
    let plot = view
        .plots
        .iter()
        .find(|p| p.axis_ids.contains(&axis.id))
        .ok_or("The axis is not associated with a plot (dc-zjsg)")?;
    let (low, high) = if plot.kind == ChartKind::Scatter {
        let axes = value_axes(&view.axes, &plot.axis_ids, true)?;
        let x = if axes[0].id == axis.id { axis } else { axes[0] };
        let y = if axes[1].id == axis.id { axis } else { axes[1] };
        if y.id == axis.id {
            return scatter_scale(&view, &[plot], axis);
        }
        scatter_scale_ranges(plot, x.log_base.is_some(), y.log_base.is_some()).0
    } else if matches!(
        plot.kind,
        ChartKind::Column | ChartKind::Bar | ChartKind::Line | ChartKind::Area
    ) {
        return category_scale(&view, plot);
    } else {
        return Err("This plot has no editable value axis (dc-zjsg)".into());
    };
    chart_scale(low, high, Some(axis))
}
/// Axis title and tick-label format edits (dc-oxh8w.12): the retained writer saves both.
pub(crate) fn prepare_axis_labels(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    id: u32,
    title: Option<Option<String>>,
    number_format: Option<Option<String>>,
) -> Result<Vec<crate::CellEdit>, String> {
    prepare_properties(host, sheet, revision, part, None, false, None)?;
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let chart = charts
        .iter_mut()
        .find(|c| c.part == part)
        .ok_or("The chart is unavailable")?;
    check_axes_for_edit(host, sheet, part)?;
    let axis = chart
        .axes
        .iter_mut()
        .find(|a| a.id == id)
        .ok_or("The axis identity changed; reopen its controls (dc-zjsg)")?;
    if let Some(title) = title {
        (axis.title, axis.title_formula) = (title, None);
    }
    if let Some(format) = number_format {
        axis.number_format = format;
    }
    host.loaded()
        .check_chart_properties(sheet, chart)
        .map_err(|e| e.to_string())?;
    if charts == host.model().definitions().charts(sheet) {
        return Ok(Vec::new());
    }
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}
pub(crate) fn prepare_log_axis(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    id: u32,
    base: Option<String>,
) -> Result<Vec<crate::CellEdit>, String> {
    prepare_properties(host, sheet, revision, part, None, false, None)?;
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let chart = charts
        .iter_mut()
        .find(|c| c.part == part)
        .ok_or("The chart is unavailable")?;
    check_axes_for_edit(host, sheet, part)?;
    value_axes(
        &chart.axes,
        &chart.plots[0].axis_ids,
        chart.plots[0].kind == "scatterChart",
    )?;
    let axis = chart
        .axes
        .iter_mut()
        .find(|a| a.id == id && a.kind == "valAx")
        .ok_or("Choose a value axis (dc-zjsg)")?;
    axis.log_base = base
        .map(|v| {
            v.trim()
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite() && (2. ..=1000.).contains(n))
                .map(|n| n.to_string())
                .ok_or_else(|| "Use a logarithmic base from 2 to 1,000 (dc-zjsg)".to_string())
        })
        .transpose()?;
    validate_axis_view(host, sheet, part, axis).map_err(|e| format!("{e} (dc-zjsg)"))?;
    host.loaded()
        .check_chart_properties(sheet, chart)
        .map_err(|e| e.to_string())?;
    if charts == host.model().definitions().charts(sheet) {
        return Ok(Vec::new());
    }
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}

/// Associated primary/secondary axis pairs cross each other. Scatter returns X then Y.
pub fn value_axes<'a>(
    axes: &'a [calc_doc_model::ChartAxis],
    ids: &[u32],
    scatter: bool,
) -> Result<Vec<&'a calc_doc_model::ChartAxis>, String> {
    let invalid =
        || "Unassociated chart axes are preserved but not drawn or edited here".to_owned();
    if !matches!(axes.len(), 2 | 4)
        || ids.len() != 2
        || ids[0] == ids[1]
        || axes
            .iter()
            .map(|a| a.id)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != axes.len()
    {
        return Err(invalid());
    }
    let a = axes.iter().find(|a| a.id == ids[0]).ok_or_else(invalid)?;
    let b = axes.iter().find(|a| a.id == ids[1]).ok_or_else(invalid)?;
    if a.cross_axis != Some(b.id) || b.cross_axis != Some(a.id) {
        return Err(invalid());
    }
    let horizontal =
        |a: &calc_doc_model::ChartAxis| matches!(a.position.as_deref(), Some("b" | "t"));
    let vertical = |a: &calc_doc_model::ChartAxis| matches!(a.position.as_deref(), Some("l" | "r"));
    if !((horizontal(a) && vertical(b)) || (horizontal(b) && vertical(a))) {
        return Err(invalid());
    }
    if scatter {
        if a.kind != "valAx" || b.kind != "valAx" {
            return Err(invalid());
        }
        Ok(if horizontal(a) {
            vec![a, b]
        } else {
            vec![b, a]
        })
    } else {
        let (value, category) = if a.kind == "valAx" { (a, b) } else { (b, a) };
        if value.kind != "valAx" || !matches!(category.kind.as_str(), "catAx" | "dateAx") {
            return Err(invalid());
        }
        Ok(vec![value])
    }
}
/// Return numeric X coordinates, using sequential one-based point positions if any X is missing or nonnumeric.
pub fn scatter_x_values(series: &SeriesView) -> Vec<Option<f64>> {
    let xs = series
        .categories
        .iter()
        .map(|v| v.as_ref().and_then(|v| v.as_number()))
        .collect::<Vec<_>>();
    if xs.is_empty() || xs.iter().any(Option::is_none) {
        (1..=series.values.len()).map(|n| Some(n as f64)).collect()
    } else {
        xs
    }
}
/// Return linear X and Y extents of paired scatter points, including zero on both axes.
pub fn scatter_ranges(plot: &PlotView) -> ((f64, f64), (f64, f64)) {
    let (mut xl, mut xh, mut yl, mut yh) = (0f64, 0f64, 0f64, 0f64);
    for series in &plot.series {
        for (x, y) in scatter_x_values(series).iter().zip(&series.values) {
            if let (Some(x), Some(y)) = (x, y) {
                xl = xl.min(*x);
                xh = xh.max(*x);
                yl = yl.min(*y);
                yh = yh.max(*y);
            }
        }
    }
    ((xl, xh), (yl, yh))
}

/// The scale of a bubble plot's horizontal (`across`) or vertical axis, with room for its largest bubble.
pub fn bubble_scale(chart: &ChartView, plot: &PlotView, axis: &ChartAxis, across: bool) -> Result<ChartScale, String> {
    let (low, high) = plot.series.iter()
        .flat_map(|series| scatter_x_values(series).into_iter().zip(&series.values).filter_map(|(x, y)| x.zip(*y)))
        .filter(|(x, y)| x.is_finite() && y.is_finite())
        .map(|(x, y)| if across { (x, x) } else { (y, y) })
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        .unwrap_or((0., 0.));
    fitted_scale(low, high, Some(axis), Some(AxisFit::for_bubbles(chart.size, axis_font(chart, axis.id), plot.bubble_scale, across)))
}

/// Convert supported 2-D plots without replacing their series identities or source references.
pub(crate) fn prepare_type(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    plot: u32,
    kind: &str,
    stacked: bool,
) -> Result<Vec<crate::CellEdit>, String> {
    prepare_properties(host, sheet, revision, part, None, false, None)?;
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let chart = charts
        .iter_mut()
        .find(|c| c.part == part)
        .ok_or("The chart is unavailable")?;
    check_axes_for_edit(host, sheet, part)?;
    if chart.plots.len() > 3 || plot as usize >= chart.plots.len() {
        return Err("Choose a plot in a single chart or a category combination of up to three plots (dc-zjsg)".into());
    }
    let combo = chart.plots.len() > 1;
    if combo && kind == "bar" {
        return Err("Combination type changes use vertical plots (dc-zjsg)".into());
    }
    if combo
        && stacked
        && chart.axes.iter().any(|a| {
            a.kind == "valAx"
                && a.position.as_deref() == Some("r")
                && chart.plots[plot as usize].axis_ids.contains(&a.id)
        })
    {
        return Err("Changing secondary-axis combination plots to stacked grouping is not modelled (dc-zjsg)".into());
    }
    if stacked
        && chart
            .axes
            .iter()
            .any(|a| a.log_base.is_some() && chart.plots[plot as usize].axis_ids.contains(&a.id))
    {
        return Err("Stacked logarithmic plots are not modelled (dc-zjsg)".into());
    }
    let p = &mut chart.plots[plot as usize];
    let category = |kind: &str| matches!(kind, "barChart" | "lineChart" | "areaChart");
    let pie = |kind: &str| matches!(kind, "pieChart" | "doughnutChart");
    let (next, direction) = match kind {
        "column" => ("barChart", Some("col")),
        "bar" => ("barChart", Some("bar")),
        "line" => ("lineChart", None),
        "area" => ("areaChart", None),
        "pie" => ("pieChart", None),
        "doughnut" => ("doughnutChart", None),
        _ => return Err("Choose a supported two-dimensional chart type (dc-zjsg)".into()),
    };
    if category(&p.kind) && category(next) {
        value_axes(&chart.axes, &p.axis_ids, false).map_err(|e| format!("{e} (dc-zjsg)"))?;
        let horizontal = p.kind == "barChart" && p.bar_direction.as_deref() == Some("bar");
        if !combo && horizontal != (kind == "bar") {
            for axis in &mut chart.axes {
                axis.position = axis.position.as_deref().map(|pos| {
                    match pos {
                        "b" => "l",
                        "t" => "r",
                        "l" => "b",
                        "r" => "t",
                        other => other,
                    }
                    .to_owned()
                });
            }
        }
    } else if !(pie(&p.kind) && pie(next)) {
        return Err(
            "Convert within column/bar/line/area, or between pie and doughnut; scatter and cross-family conversions are not modelled (dc-zjsg)".into(),
        );
    }
    if pie(next) && p.series.len() != 1 {
        return Err(
            "Changing multi-series pie or doughnut charts is not modelled (dc-zjsg)".into(),
        );
    }
    if pie(next) && stacked {
        return Err("Pie and doughnut charts do not have stacked grouping".into());
    }
    let was_bars = p.kind == "barChart";
    if p.kind != next {
        // The new kind has its plain look: a straight line without markers, bars that keep their color below zero.
        for series in &mut p.series {
            series.smooth = false;
            (series.invert, series.invert_color) = (false, None);
            series.marker = (next == "lineChart")
                .then(|| calc_doc_model::ChartMarker { symbol: Some("none".into()), ..Default::default() });
        }
        p.hole = if next == "doughnutChart" { 50 } else { 0 };
    }
    p.kind = next.into();
    p.bar_direction = direction.map(str::to_owned);
    if next == "barChart" {
        // An area's edges stand on the first and last category; bars need the room around them.
        for axis in chart.axes.iter_mut().filter(|axis| axis.kind == "valAx" && p.axis_ids.contains(&axis.id)) {
            if axis.cross_between.as_deref() == Some("midCat") {
                axis.cross_between = Some("between".into());
            }
        }
    }
    let bars = next == "barChart";
    // As the change is saved: a stack's bars lie on each other, others side by side.
    if !bars {
        (p.bar_gap, p.bar_overlap) = (0, 0);
    } else {
        if !was_bars {
            p.bar_gap = 150;
        }
        if !was_bars || p.grouping.as_deref() != Some(if stacked { "stacked" } else { "clustered" }) {
            p.bar_overlap = if stacked { 100 } else { 0 };
        }
    }
    p.grouping = category(next).then(|| {
        if stacked {
            "stacked"
        } else if next == "barChart" {
            "clustered"
        } else {
            "standard"
        }
        .into()
    });
    host.loaded()
        .check_chart_properties(sheet, chart)
        .map_err(|e| e.to_string())?;
    if charts == host.model().definitions().charts(sheet) {
        return Ok(Vec::new());
    }
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}

pub(crate) fn cell_a1(at: CellKey) -> String {
    let mut n = at.column();
    let mut letters = String::new();
    while n > 0 {
        n -= 1;
        letters.insert(0, (b'A' + (n % 26) as u8) as char);
        n /= 26;
    }
    format!("{letters}{}", at.row())
}
/// `=SERIES(name, categories, values, order)` over the references and literals the series holds, the `number`th of its chart.
pub(crate) fn series_formula(series: &calc_doc_model::ChartSeries, number: usize) -> String {
    let [name, categories, values] = series_texts(series);
    format!("=SERIES({name},{categories},{values},{number})")
}

/// The name, the categories and the values of a series as its `SERIES` formula has them.
pub fn series_texts(series: &calc_doc_model::ChartSeries) -> [String; 3] {
    [source_text(series.name.as_ref(), true), source_text(series.categories.as_ref(), false), source_text(series.values.as_ref(), false)]
}

/// The same for the sizes of a bubble series.
pub fn sizes_text(series: &calc_doc_model::ChartSeries) -> String {
    source_text(series.bubble_sizes.as_ref(), false)
}

/// The same for custom amounts of error bars.
pub fn amounts_text(amounts: Option<&calc_doc_model::ChartData>) -> String {
    source_text(amounts, false)
}

fn source_text(source: Option<&calc_doc_model::ChartData>, named: bool) -> String {
    let Some(data) = source else {
        return String::new();
    };
    if let Some(formula) = &data.formula {
        return excel_reference(formula);
    }
    if data.cache.is_empty() {
        return String::new();
    }
    let points = data
        .cache
        .iter()
        .map(|point| {
            point.as_ref().map(|point| {
                if data.numeric {
                    point.clone()
                } else {
                    format!("\"{}\"", point.replace('"', "\"\""))
                }
            })
        })
        .collect::<Option<Vec<_>>>();
    // A name in words stands without the braces of an array.
    points
        .map(|points| if named { points.join(",") } else { format!("{{{}}}", points.join(",")) })
        .unwrap_or_default()
}
/// A sheet name as Excel writes it in a formula: quoted only when it has to be.
pub(crate) fn excel_reference(canonical: &str) -> String {
    let Some(rest) = canonical.strip_prefix('\'') else {
        return canonical.to_owned();
    };
    let Some(end) = rest.find("'!") else {
        return canonical.to_owned();
    };
    let (name, tail) = rest.split_at(end);
    let word = name
        .chars()
        .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_');
    let letters = name.chars().take_while(char::is_ascii_alphabetic).count();
    let cell_like = (1..=3).contains(&letters)
        && letters < name.len()
        && name[letters..].chars().all(|c| c.is_ascii_digit());
    let r1c1 = name.strip_prefix(['R', 'r']).is_some_and(|r| {
        r.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, 'C' | 'c'))
    });
    if word && !cell_like && !r1c1 && !name.contains("''") {
        format!("{name}{}", &tail[1..])
    } else {
        canonical.to_owned()
    }
}

/// `area` as an absolute reference with its sheet, the name quoted only when it has to be, as Excel writes it (Q0).
fn reference_text(host: &HostState, area: calc_value::GridArea) -> Option<String> {
    let sheet_name = host.model().sheet_by_id(area.sheet())?.name().text().to_string_lossy().replace('\'', "''");
    let a1 = |at: CellKey| {
        let mut n = at.column();
        let mut letters = String::new();
        while n > 0 {
            n -= 1;
            letters.insert(0, (b'A' + (n % 26) as u8) as char);
            n /= 26;
        }
        format!("${letters}${}", at.row())
    };
    let first = a1(area.first());
    let last = a1(area.last());
    let cells = if first == last { first } else { format!("{first}:{last}") };
    Some(excel_reference(&format!("'{sheet_name}'!{cells}")))
}

fn range_data(
    host: &HostState,
    origin: CellKey,
    text: &str,
    numeric: bool,
    single: bool,
) -> Result<ChartData, String> {
    let text = text.trim().trim_start_matches('=').trim();
    // Several ranges in brackets are one source, read one after the other.
    let areas = if text.starts_with('(') && !single { host.chart_areas(text, origin) } else { Vec::new() };
    if areas.len() > 1 {
        let lines = areas.iter().all(|area| area.row_count() == 1 || area.column_count() == 1);
        if !lines || areas.iter().map(|area| area.cell_count()).sum::<u64>() > crate::validation::LIST_LIMIT as u64 {
            return Err("Each range of a chart must be one row or column, together at most 32,767 cells (dc-zjsg)".into());
        }
        let texts = areas.iter().map(|area| reference_text(host, *area)).collect::<Option<Vec<_>>>().ok_or("The source worksheet is unavailable")?;
        return Ok(ChartData { formula: Some(format!("({})", texts.join(","))), cache: Vec::new(), numeric });
    }
    let crate::ReferenceTarget::Area(area) = host.resolve_reference_text(origin, text) else {
        return Err(
            "Use a single worksheet cell or a one-row or one-column A1 range (dc-zjsg)".into(),
        );
    };
    let count = u64::from(area.row_count()) * u64::from(area.column_count());
    if count > crate::validation::LIST_LIMIT as u64
        || (area.row_count() > 1 && area.column_count() > 1)
        || (single && count != 1)
    {
        return Err("Chart ranges must be one row or column with at most 32,767 cells; a title reference must be one cell (dc-zjsg)".into());
    }
    // Canonical absolute references keep edits independent of the selected cell.
    Ok(ChartData {
        formula: Some(reference_text(host, area).ok_or("The source worksheet is unavailable")?),
        cache: Vec::new(),
        numeric,
    })
}
/// Build column- or row-oriented series from one selection, with explicit header/category choices.
/// What frames a chart a command makes: its anchor, its identity and its title and legend.
pub(crate) struct NewChart {
    pub anchor: calc_doc_model::ChartAnchor,
    /// The shape identity a macro's chart takes (its name is `Chart <id - 1>`); `None` for the
    /// interface's, which takes the first free `Chart N`.
    pub drawing_id: Option<u32>,
    /// The first `c16:uniqueId` counter of a macro's chart (Excel, dc-piw0.10 Q17: 0 for
    /// `Shapes.AddChart2`; for `ChartObjects.Add` the value is not yet explained, 2 stands as before).
    pub unique_start: u32,
    pub title: Option<String>,
    /// `c:autoTitleDeleted`: false lets Excel title a one-series chart with its series name.
    pub auto_title_deleted: bool,
    pub legend: bool,
    /// Made on the page, so its looks are stated, as the style of Excel's own Insert states them.
    pub styled: bool,
}

/// The frame of the chart on a chart sheet: an absolute anchor over the sheet (dc-oxh8w.23; the size Excel
/// writes for a new chart sheet at the default page, in EMU).
pub(crate) const CHART_SHEET_FRAME: calc_doc_model::ChartAnchor =
    calc_doc_model::ChartAnchor::Absolute {
        x: 0,
        y: 0,
        width: 9_293_678,
        height: 6_000_000,
    };

/// Whether the sheet is a chart sheet.
/// Drops the looks of a title and a legend that the chart no longer has: a new one begins with Excel's own. (dc-3zb90)
pub(crate) fn forget_removed(chart: &mut calc_doc_model::Chart) {
    let mut gone: Vec<String> = chart.axes.iter().filter(|axis| axis.title.is_none()).map(|axis| format!("axis-title:{}", axis.id)).collect();
    if chart.title.is_none() && chart.title_formula.is_none() && !chart.automatic_title() {
        gone.push("title".into());
    }
    if chart.legend.is_none() {
        gone.push("legend".into());
        chart.legend_hidden.clear();
        gone.extend(chart.element_text.keys().filter(|key| key.starts_with("legend-entry:")).cloned());
    }
    crate::chart_styles::dress_added(chart);
    for part in gone {
        chart.element_text.remove(&part);
        chart.element_paint.remove(&part);
        chart.element_turn.remove(&part);
        chart.element_place.remove(&part);
        chart.settings.retain(|name, _| !name.strip_prefix(&part).is_some_and(|rest| rest.starts_with('/')));
    }
}

pub(crate) fn is_chart_sheet(host: &HostState, sheet: SheetId) -> bool {
    host.model()
        .sheet_by_id(sheet)
        .is_some_and(|s| s.kind() == calc_doc_model::SheetKind::Chart)
}

pub(crate) fn editable(host: &HostState, sheet: SheetId, fail: &dyn Fn(&str) -> String) -> Result<(), String> {
    // A sheet added since the file was opened has no loaded part; the saver writes it from the model.
    let source = host.loaded().sheet(sheet);
    if source.is_none() && host.model().sheet_by_id(sheet).is_none() {
        return Err(fail("The sheet is not in the workbook any more"));
    }
    if source.is_some_and(|s| s.is_macro_sheet()) || host.objects_are_protected(sheet) {
        return Err(fail("Creating charts requires an editable worksheet"));
    }
    if host.loaded().workbook_part().ends_with(".bin") {
        return Err(fail("Save as XLSX and reopen before creating charts"));
    }
    Ok(())
}

/// The colors and line widths (in EMU) of a chart made on the page.
const INTERFACE_GRID: &str = "D9D9D9";
const INTERFACE_AXIS: &str = "595959";
const INTERFACE_HAIRLINE: u32 = 9_525;
const INTERFACE_LINE: u32 = 28_575;
/// The white line between the slices of a pie.
const INTERFACE_SLICE: u32 = 19_050;

/// The look of an axis of a chart made on the page: quiet gridlines, and a line on the category axis alone.
fn interface_axis(axis: &mut ChartAxis) {
    let line = |color: &str| calc_doc_model::ChartPaint {
        line: Some(color.into()),
        width: Some(INTERFACE_HAIRLINE),
        ..Default::default()
    };
    (axis.major_tick, axis.minor_tick) = (Some("none".into()), Some("none".into()));
    if axis.kind == "valAx" {
        axis.paint.no_line = true;
        axis.line_hidden = true;
    } else {
        axis.paint = line(INTERFACE_AXIS);
    }
    if axis.major_gridlines.is_some() {
        axis.major_gridlines = Some(line(INTERFACE_GRID));
    }
}

fn of_2016(chart: &calc_doc_model::Chart) -> bool {
    chart.plots.iter().any(|plot| plot.kind.starts_with("cx:"))
}

/// Whether the chart has no style on record and the texts of a chart made on the page.
pub(crate) fn page_look(chart: &calc_doc_model::Chart) -> bool {
    chart.looks.style == 0
        && (of_2016(chart) || chart.text_style.size == Some(900) && chart.text_style.color.as_deref() == Some(INTERFACE_AXIS))
}

/// The chart with the fills and lines it had when it was made on the page. The arrangement stays, and what has none.
pub(crate) fn as_made(chart: &calc_doc_model::Chart) -> calc_doc_model::Chart {
    let mut made = chart.clone();
    let modern = of_2016(chart);
    if let Some(title) = made.element_text.get_mut("title") {
        let color = (!modern).then(|| INTERFACE_AXIS.to_owned());
        *title = calc_doc_model::ChartTextStyle { size: Some(1400), bold: Some(false), color, ..Default::default() };
    }
    (made.area_fill, made.area_paint) = Default::default();
    made.area_border = calc_doc_model::ChartBorder { color: Some(INTERFACE_GRID.into()), width: Some(INTERFACE_HAIRLINE), ..Default::default() };
    (made.plot_fill, made.plot_paint, made.plot_border) = Default::default();
    for axis in &mut made.axes {
        (axis.paint, axis.line_color, axis.line_hidden, axis.major_gridline_color) = Default::default();
        if modern {
            axis.major_gridlines = axis.major_gridlines.as_ref().map(|_| Default::default());
            axis.minor_gridlines = axis.minor_gridlines.as_ref().map(|_| Default::default());
            continue;
        }
        let ticks = (axis.major_tick.take(), axis.minor_tick.take());
        interface_axis(axis);
        (axis.major_tick, axis.minor_tick) = ticks;
        axis.minor_gridlines = axis.minor_gridlines.as_ref().map(|_| gridline_look(true));
    }
    made.data_table = made.data_table.as_ref().map(|table| calc_doc_model::ChartDataTable { paint: gridline_look(false), ..table.clone() });
    for plot in &mut made.plots {
        let kind = plot.kind.clone();
        for series in &mut plot.series {
            let bare = matches!(kind.as_str(), "scatterChart" | "stockChart") && series.paint.no_line;
            (series.fill, series.line, series.paint) = Default::default();
            series.points.clear();
            series.marker.iter_mut().for_each(|marker| marker.paint = Default::default());
            series.paint.no_line = bare;
            match kind.as_str() {
                "pieChart" | "doughnutChart" => {
                    let (color, width) = (Some("FFFFFF".to_owned()), Some(INTERFACE_SLICE));
                    (series.line.color, series.line.width) = (color.clone(), width);
                    (series.paint.line, series.paint.width) = (color, width);
                }
                "lineChart" => (series.line.width, series.paint.width) = (Some(INTERFACE_LINE), Some(INTERFACE_LINE)),
                "stockChart" => series.paint.width = Some(INTERFACE_LINE),
                "bubbleChart" => interface_points(&kind, series),
                _ => {}
            }
        }
    }
    made
}

/// The look of gridlines the page adds to a chart: those of a new chart, and fainter minor ones.
pub(crate) fn gridline_look(minor: bool) -> calc_doc_model::ChartPaint {
    calc_doc_model::ChartPaint {
        line: Some(if minor { "F2F2F2" } else { INTERFACE_GRID }.into()),
        width: Some(INTERFACE_HAIRLINE),
        ..Default::default()
    }
}

/// The table under the plot of a chart made on the page, with or without legend keys.
pub(crate) fn data_table_look(keys: bool) -> calc_doc_model::ChartDataTable {
    calc_doc_model::ChartDataTable {
        horizontal: true,
        vertical: true,
        outline: true,
        keys,
        paint: gridline_look(false),
        text: calc_doc_model::ChartTextStyle { size: Some(900), bold: Some(false), color: Some(INTERFACE_AXIS.into()), ..Default::default() },
    }
}

/// How a kind of chart reads the lines of its source after the categories.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SourceShape {
    /// Each line is a series.
    Series,
    /// Likewise, and the categories are X values.
    Points,
    /// The categories are X values, and each two lines the Y values and the sizes of a series.
    Bubbles,
    /// The first line is the only series.
    First,
    /// Likewise, and the values have no names.
    Counted,
    /// The first line is the only series, and the categories may be several levels.
    Levels,
}

impl SourceShape {
    pub(crate) fn of(kind: &str) -> Self {
        match kind {
            "scatter" | "scatterChart" => Self::Points,
            "bubble" | "bubbleChart" => Self::Bubbles,
            "waterfall" | "funnel" | "pareto" => Self::First,
            "histogram" => Self::Counted,
            "treemap" | "sunburst" => Self::Levels,
            _ => Self::Series,
        }
    }

    /// How the chart of `plot` reads its cells.
    pub(crate) fn of_plot(plot: &calc_doc_model::ChartPlot) -> Self {
        match plot.kind.as_str() {
            "cx:waterfall" | "cx:funnel" => Self::First,
            "cx:treemap" | "cx:sunburst" => Self::Levels,
            "cx:clusteredColumn" if plot.pareto => Self::First,
            "cx:clusteredColumn" => Self::Counted,
            kind => Self::of(kind),
        }
    }
}

/// The series a source range holds: along rows or columns, with the first row or column as the
/// series names and/or the categories. Returns them with the number of series.
pub(crate) fn make_series(
    host: &HostState,
    area: calc_value::GridArea,
    shape: SourceShape,
    rows: bool,
    headers: u32,
    categories: u32,
    fail: &dyn Fn(&str) -> String,
) -> Result<Vec<calc_doc_model::ChartSeries>, String> {
    use calc_doc_model::ChartSeries;
    let scatter = matches!(shape, SourceShape::Points | SourceShape::Bubbles);
    let sheet = area.sheet();
    let (length, width) = if rows {
        (area.column_count(), area.row_count())
    } else {
        (area.row_count(), area.column_count())
    };
    let points = length
        .checked_sub(headers)
        .filter(|n| *n > 0)
        .ok_or_else(|| fail("Select at least one data point after the series names"))?;
    let count = width
        .checked_sub(categories)
        .filter(|n| *n > 0)
        .ok_or_else(|| fail("Select at least one values series after the categories"))?;
    if count > 255 || points > 32767 || u64::from(points) * u64::from(count) > 262144 {
        return Err(fail(
            "Use at most 255 series, 32,767 points per series and 262,144 points in total",
        ));
    }
    let cell = |major: u32, minor: u32| {
        CellKey::new(
            sheet,
            area.first().row() + if rows { minor } else { major },
            area.first().column() + if rows { major } else { minor },
        )
        .unwrap()
    };
    let data = |first: CellKey, last: CellKey, numeric: bool| {
        range_data(
            host,
            area.first(),
            &format!("{}:{}", cell_a1(first), cell_a1(last)),
            numeric,
            false,
        )
    };
    // A scatter chart's X values are numbers, unless they are text, which Excel keeps as text
    // (`c:strRef`) and plots as 1, 2, 3 (dc-piw0.10 Q17).
    let text_x = host
        .model()
        .cell(cell(headers, 0))
        .is_some_and(|c| matches!(c, crate::CellInput::Text(_)));
    let count = match shape {
        SourceShape::Series | SourceShape::Points => count,
        SourceShape::Bubbles => count.div_ceil(2),
        SourceShape::First | SourceShape::Counted | SourceShape::Levels => 1,
    };
    // Several category lines over several points are names in levels, which points in a plane do not have.
    let levels = categories > 1 && points > 1 && matches!(shape, SourceShape::Series | SourceShape::First);
    if categories > 1 && points > 1 && scatter {
        return Err(fail("X values in several columns are not modelled"));
    }
    let cats = if shape == SourceShape::Counted {
        None
    } else if categories > 1 && points > 1 {
        let area = calc_value::GridArea::new(cell(headers, 0), cell(length - 1, categories - 1)).map_err(|_| fail("Select the names beside the values"))?;
        Some(ChartData { formula: reference_text(host, area), ..Default::default() })
    } else if categories > 0 {
        Some(data(
            cell(headers, 0),
            cell(length - 1, categories - 1),
            scatter && !text_x,
        )?)
    } else {
        None
    };
    let mut series = Vec::new();
    for i in 0..count {
        let minor = categories + if shape == SourceShape::Bubbles { 2 * i } else { i };
        let name = if headers > 0 {
            Some(data(cell(0, minor), cell(headers - 1, minor), false)?)
        } else {
            None
        };
        series.push(ChartSeries {
            order: None,
            index: i,
            exploded: Vec::new(),
            moved_points: Vec::new(),
            point_markers: Vec::new(),
            show_values: None,
            outer_levels: Vec::new(),
            value_labels_source_linked: false,
            name,
            categories: cats.clone(),
            values: Some(data(cell(headers, minor), cell(length - 1, minor), true)?),
            fill: None,
            line: Default::default(),
            unique_id: None,
            filtered: false,
            bubble_sizes: if shape == SourceShape::Bubbles && minor + 1 == width {
                // Y values without sizes beside them: all bubbles are one size (Excel, dc-zjsg.6).
                Some(ChartData { cache: vec![Some("1".into()); points as usize], numeric: true, ..Default::default() })
            } else if shape == SourceShape::Bubbles {
                Some(data(cell(headers, minor + 1), cell(length - 1, minor + 1), true)?)
            } else {
                None
            },
            trendlines: Vec::new(),
            error_bars: Vec::new(),
            labels: None,
            // Excel's own scatter chart has no line between its points.
            paint: calc_doc_model::ChartPaint { no_line: shape == SourceShape::Points, ..Default::default() },
            marker: None,
            smooth: false,
            invert: false,
            invert_color: None,
            label_cells: None,
            points: Vec::new(),
        });
    }
    if levels {
        for series in &mut series {
            let (names, outer) = host.category_levels(series, area.first(), None).ok_or_else(|| fail("Select the names beside the values"))?;
            if let Some(held) = &mut series.categories {
                held.cache = names.values.iter().map(|name| name.as_ref().map(text_of).filter(|name| !name.is_empty())).collect();
            }
            series.outer_levels = outer;
        }
    }
    Ok(series)
}

pub(crate) fn prepare_create(
    host: &HostState,
    revision: u64,
    area: calc_value::GridArea,
    kind: &str,
    rows: bool,
    headers: bool,
    categories: bool,
) -> Result<Vec<crate::CellEdit>, String> {
    let fail = |s: &str| format!("{s} (dc-zjsg)");
    if revision != host.revision().get() {
        return Err(fail("The workbook changed; select the chart data again"));
    }
    let sheet = area.sheet();
    editable(host, sheet, &fail)?;
    let series = make_series(
        host,
        area,
        SourceShape::of(kind),
        rows,
        u32::from(headers),
        u32::from(categories),
        &fail,
    )?;
    let count = series.len() as u32;
    assemble(
        host,
        sheet,
        kind,
        series,
        count,
        NewChart {
            anchor: ChartAnchor::OneCell {
                from: DrawingPoint {
                    column: area.last().column().saturating_add(1).min(16383),
                    row: area.first().row() - 1,
                    ..Default::default()
                },
                width: 640 * 9525,
                height: 360 * 9525,
            },
            drawing_id: None,
            unique_start: 0,
            title: None,
            auto_title_deleted: true,
            legend: true,
            styled: true,
        },
        &fail,
    )
}

/// A chart without data, as `ChartObjects.Add` and `Shapes.AddChart2` make one (dc-piw0.2): the
/// chart type's plot and axes with no series, framed by `new`.
pub(crate) fn prepare_create_empty(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    kind: &str,
    new: NewChart,
) -> Result<Vec<crate::CellEdit>, String> {
    let fail = |s: &str| format!("{s} (dc-piw0)");
    if revision != host.revision().get() {
        return Err(fail("The workbook changed; read the sheet again"));
    }
    editable(host, sheet, &fail)?;
    assemble(host, sheet, kind, Vec::new(), 0, new, &fail)
}

/// The first line of numbers of a scatter chart is its X values, and so is that of a bubble chart where the others make
/// pairs of Y values and sizes.
pub(crate) fn with_x_values(shape: SourceShape, area: calc_value::GridArea, layout: &mut crate::chart_source::SourceLayout) {
    let lines = if layout.rows { area.row_count() } else { area.column_count() };
    if layout.categories == 0 && lines > 1 && (shape == SourceShape::Points || shape == SourceShape::Bubbles && lines % 2 == 1) {
        layout.categories = 1;
    }
}

/// Insert > Charts: a chart of `kind` over `selected`, made in one step as `Shapes.AddChart2` makes it (a title, a
/// legend once there is data, the default 360 by 216 points) in the middle of the cells `shown`. Without data at the
/// selection the chart is empty. `by_rows` says which way the series run where that is known.
pub(crate) fn prepare_insert(
    host: &HostState,
    selected: calc_value::GridArea,
    kind: &str,
    shown: calc_value::GridArea,
    by_rows: Option<bool>,
) -> Result<Vec<crate::CellEdit>, String> {
    let fail = |s: &str| s.to_owned();
    let sheet = selected.sheet();
    editable(host, sheet, &fail)?;
    // Whole rows and columns stand for their used part.
    let whole = selected.row_count() == calc_value::MAX_ROWS || selected.column_count() == calc_value::MAX_COLUMNS;
    let selected = if whole { host.used_area(sheet).and_then(|used| used.intersection(selected)) } else { Some(selected) };
    let mut series = Vec::new();
    if let Some(area) = selected.and_then(|area| crate::chart_source::data_region(host, area)) {
        let shape = SourceShape::of(kind);
        // Rows or columns as for any other chart, also for a bubble chart and a stock (Excel, dc-zjsg.6).
        let mut layout = crate::chart_source::source_layout(host, area, by_rows, None);
        with_x_values(shape, area, &mut layout);
        series = make_series(host, area, shape, layout.rows, layout.headers, layout.categories, &fail)?;
    }
    for (id, one) in (0..).zip(series.iter_mut()) {
        one.unique_id = Some(id);
    }
    let combo = kind.starts_with("combo");
    if combo && series.len() < 2 {
        return Err("Select at least two series for a combination chart.".into());
    }
    if series.is_empty() && matches!(kind, "treemap" | "sunburst" | "histogram" | "pareto" | "box-whisker" | "waterfall" | "funnel" | "stock") {
        return Err("Select the data for this chart first.".into());
    }
    if kind == "stock" && !matches!(series.len(), 3 | 4) {
        return Err("Select the high, low and closing prices for a stock chart, in that order, with or without the opening prices before them.".into());
    }
    let next = series.len() as u32;
    // The first series alone shows in a pie or doughnut, which keeps the others (Excel Q17).
    let count = if combo { next } else { 0 };
    let corner = |at: CellKey, end: u32| DrawingPoint { row: at.row() - 1 + end, column: at.column() - 1 + end, ..Default::default() };
    let (left, top, width, height) = host.anchor_rectangle(
        sheet,
        &ChartAnchor::TwoCell { from: corner(shown.first(), 0), to: corner(shown.last(), 1) },
    );
    let (chart_width, chart_height) = (360.0, 216.0);
    let left = left + ((width - chart_width) / 2.0).max(0.0);
    let top = top + ((height - chart_height) / 2.0).max(0.0);
    // The title of the charts of 2016 says its text; Excel names the others itself. One series needs no legend, except
    // in a pie or doughnut (Excel 16.0.20625, dc-zjsg.6), and with these kinds.
    let modern = matches!(kind, "treemap" | "sunburst" | "histogram" | "pareto" | "box-whisker" | "waterfall" | "funnel");
    let legend = next > 1 || next == 1 && (modern || matches!(kind, "pie" | "doughnut"));
    assemble(
        host,
        sheet,
        kind,
        series,
        count,
        NewChart {
            anchor: ChartAnchor::TwoCell {
                from: host.point_at(sheet, left, top),
                to: host.point_at(sheet, left + chart_width, top + chart_height),
            },
            drawing_id: Some(host.next_drawing_id(sheet)),
            unique_start: next,
            title: modern.then(|| "Chart Title".into()),
            auto_title_deleted: false,
            legend,
            styled: true,
        },
        &fail,
    )
}

/// Whether the file the workbook was opened from holds the chart part (on any sheet).
pub(crate) fn file_held(host: &HostState, part: &str) -> bool {
    host.loaded()
        .model()
        .definitions()
        .all_charts()
        .any(|(_, held)| held.iter().any(|c| c.part == part))
}

/// Whether the saver writes the chart from a part of the file, its own or the one it was copied from: it changes as far
/// as the saver can rewrite that part.
pub(crate) fn from_file(host: &HostState, chart: &calc_doc_model::Chart) -> bool {
    chart.copy_of.is_some() || file_held(host, &chart.part)
}

/// The chart on its own, to be put somewhere under another part: its frame and its references are those of the sheet as it
/// is now, and one the file holds says which part it comes from.
pub(crate) fn own_copy(host: &HostState, sheet: SheetId, chart: &calc_doc_model::Chart) -> calc_doc_model::Chart {
    let mut copy = host.current_chart(sheet, chart).into_owned();
    if let Some(anchor) = host.current_anchor(sheet, &chart.anchor, chart.edit_as.as_deref(), chart.made) {
        copy.anchor = anchor;
    }
    if copy.copy_of.is_none() && file_held(host, &chart.part) {
        copy.copy_of = Some(chart.part.clone());
    }
    copy.made = true;
    copy
}

/// `Chart.Location`: a chart this session made moves from `sheet` to `to`, a chart sheet (one chart, the sheet's
/// absolute frame) or a worksheet (a two-cell frame at `place` in points), keeping its part, plots and axes.
pub(crate) fn prepare_move(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    to: SheetId,
    place: [f64; 4],
) -> Result<Vec<crate::CellEdit>, String> {
    let fail = |s: &str| format!("{s} (dc-oxh8w.3)");
    if revision != host.revision().get() {
        return Err(fail("The workbook changed; read the chart again"));
    }
    let mut source = host.model().definitions().charts(sheet).to_vec();
    let index = source
        .iter()
        .position(|c| c.part == part)
        .ok_or_else(|| fail("The chart no longer exists"))?;
    let file_held = file_held(host, part);
    if sheet == to {
        return Err(fail("The chart is on that sheet"));
    }
    editable(host, to, &fail)?;
    let mut chart = source.remove(index);
    let mut target = host.model().definitions().charts(to).to_vec();
    let id = host.next_drawing_id(to);
    if is_chart_sheet(host, to) {
        if !target.is_empty() {
            return Err(fail("A chart sheet holds one chart"));
        }
        chart.anchor = CHART_SHEET_FRAME;
    } else {
        let [left, top, width, height] = place;
        if ![left, top, width, height]
            .into_iter()
            .all(|v| v.is_finite() && (0.0..=1.0e7).contains(&v))
        {
            return Err(fail("Use a position and a size on the worksheet"));
        }
        let anchor = calc_doc_model::ChartAnchor::TwoCell {
            from: host.point_at(to, left, top),
            to: host.point_at(to, left + width, top + height),
        };
        chart.anchor = crate::shapes::stated_anchor(host, to, anchor, &chart).map_err(|reason| fail(&reason))?;
    }
    // A chart the file holds keeps its name and its part: its frame is written anew on the sheet that receives it.
    if !file_held {
        chart.drawing_id = Some(id);
        chart.name = format!("Chart {}", id - 1);
    }
    target.push(chart);
    host.loaded()
        .check_chart_set_on(to, &target, is_chart_sheet(host, to))
        .map_err(|e| e.to_string())?;
    Ok(vec![
        crate::CellEdit::Charts {
            sheet,
            charts: source,
        },
        crate::CellEdit::Charts {
            sheet: to,
            charts: target,
        },
    ])
}

/// `Chart.SetSourceData`: the series of a chart this session made become those of `area`, the
/// chart keeping its type, frame, name, title and legend.
pub(crate) fn prepare_set_source(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    area: calc_value::GridArea,
    rows: bool,
    headers: u32,
    categories: u32,
) -> Result<Vec<crate::CellEdit>, String> {
    let fail = |s: &str| format!("{s} (dc-piw0)");
    if revision != host.revision().get() {
        return Err(fail("The workbook changed; read the chart again"));
    }
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let index = charts
        .iter()
        .position(|c| c.part == part)
        .ok_or_else(|| fail("The chart no longer exists"))?;
    // What the file holds beside the cells stays, and so does the look of each series.
    if from_file(host, &charts[index]) {
        let mut changed = charts[index].clone();
        if area.cell_count() == 1 && host.model().cell(area.first()).is_none() {
            changed.plots.iter_mut().for_each(|plot| plot.series.clear());
        } else {
            changed = crate::chart_design::plotted(host, sheet, &changed, area, Some(rows), true)?;
        }
        return crate::chart_design::replaced(host, sheet, part, changed);
    }
    if charts[index].plots.len() != 1 {
        return Err(fail("Only a chart with one plot takes new source data"));
    }
    let shape = SourceShape::of(&charts[index].plots[0].kind);
    let mut layout = crate::chart_source::SourceLayout { rows, headers, categories };
    with_x_values(shape, area, &mut layout);
    let categories = layout.categories;
    // A single empty cell leaves the chart without series (Excel Q6, Q21 e5); an empty range of
    // more cells reads its first row and column as labels and plots the rest (Q21 c12, e1-e4).
    let model = host.model();
    let single_blank = area.cell_count() == 1 && model.cell(area.first()).is_none();
    let series = if single_blank {
        Vec::new()
    } else {
        make_series(host, area, shape, rows, headers, categories, &fail)?
    };
    // Excel keeps every series of a source in a pie or doughnut part (Q17); the ring or circle shows the first.
    // Excel (dc-piw0.10 Q17): the series a re-plot reuses keep their uniqueId; each new one takes the
    // chart's next counter, which never goes back.
    let mut series = series;
    let old: Vec<Option<u32>> = charts[index].plots[0]
        .series
        .iter()
        .map(|s| s.unique_id)
        .collect();
    if charts[index].drawing_id.is_some() {
        for (i, s) in series.iter_mut().enumerate() {
            s.unique_id = old.get(i).copied().flatten().or_else(|| {
                let id = charts[index].unique_next;
                charts[index].unique_next += 1;
                Some(id)
            });
        }
    }
    charts[index].plots[0].series = series;
    host.loaded()
        .check_chart_set_on(sheet, &charts, is_chart_sheet(host, sheet))
        .map_err(|e| e.to_string())?;
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}

/// What Excel's Insert gives a new chart of 2016's kinds: the gaps, the labels and the parts of a box.
fn modern_looks(plot: &mut calc_doc_model::ChartPlot, kind: &str) {
    plot.pareto = kind == "pareto";
    plot.gap_width = match kind {
        "waterfall" => Some("0.5".into()),
        "funnel" => Some("0.06".into()),
        "histogram" | "pareto" => Some("0".into()),
        "box-whisker" => Some("1".into()),
        _ => None,
    };
    if kind == "box-whisker" {
        plot.box_visibility = Some([true, false, true, false]);
    }
    // Numbers are counted into bins, in a histogram also when names stand beside them (Excel, dc-zjsg.6); a Pareto of
    // names adds up the values of each.
    let named = plot.series.first().is_some_and(|series| series.categories.is_some());
    if kind == "histogram" || kind == "pareto" && !named {
        plot.binning = Some(calc_doc_model::Binning::default());
    }
    if matches!(kind, "waterfall" | "funnel" | "treemap" | "sunburst") {
        let labels = plain_labels(&plot.kind);
        for series in &mut plot.series {
            series.labels = Some(labels.clone());
        }
    }
}

/// The labels a plot of `kind`, by its name in the file, has at first: names in a treemap or sunburst, values in others.
/// How the interface marks the points of a scatter and fills the bubbles (Excel 16.0.20625, 23 December 2026).
pub(crate) fn interface_points(kind: &str, series: &mut calc_doc_model::ChartSeries) {
    match kind {
        "scatterChart" => {
            series.marker = Some(calc_doc_model::ChartMarker { symbol: Some("circle".into()), size: Some(5), ..Default::default() });
        }
        // The seventh color is no theme color of its own, and stays automatic.
        "bubbleChart" if series.index < 6 && series.fill.is_none() => {
            series.paint = calc_doc_model::ChartPaint {
                fill: Some(format!("accent{}+alpha=75000", series.index + 1)), alpha: Some(75_000), no_line: true, ..Default::default()
            };
        }
        _ => {}
    }
}

pub(crate) fn plain_labels(kind: &str) -> calc_doc_model::ChartLabels {
    let (position, value) = match kind {
        "cx:waterfall" => (Some("outEnd"), true),
        "cx:treemap" => (Some("inEnd"), false),
        "cx:sunburst" => (Some("ctr"), false),
        _ => (None, true),
    };
    // Those of a pie are darker than the chart's other texts, which would hide on its slices (Excel 16.0.20625,
    // dc-zjsg.6: 9 points, tx1 at 75 % with 25 % added).
    let text = if kind == "pieChart" {
        calc_doc_model::ChartTextStyle { size: Some(900), color: Some("404040".into()), ..Default::default() }
    } else {
        Default::default()
    };
    calc_doc_model::ChartLabels { value, category: !value, position: position.map(str::to_owned), text, ..Default::default() }
}

/// The secondary axes of a combination as Excel makes them (UI28 combos-created.xlsx): the value axis at the right,
/// then the deleted category axis at the bottom.
pub(crate) fn secondary_axes() -> [calc_doc_model::ChartAxis; 2] {
    [
        calc_doc_model::ChartAxis {
            id: 4,
            cross_axis: Some(3),
            kind: "valAx".into(),
            position: Some("r".into()),
            cross_between: Some("between".into()),
            crosses: Some("max".into()),
            ..Default::default()
        },
        calc_doc_model::ChartAxis {
            id: 3,
            cross_axis: Some(4),
            kind: "catAx".into(),
            position: Some("b".into()),
            deleted: true,
            auto: true,
            ..Default::default()
        },
    ]
}

pub(crate) fn assemble(
    host: &HostState,
    sheet: SheetId,
    kind: &str,
    series: Vec<calc_doc_model::ChartSeries>,
    count: u32,
    new: NewChart,
    fail: &dyn Fn(&str) -> String,
) -> Result<Vec<crate::CellEdit>, String> {
    use calc_doc_model::{Chart, ChartAxis, ChartPlot};
    // UI30 P10: `column-percent`, `bar-percent`, `line-percent` and `area-percent` are the
    // 100% stacked plots (grouping percentStacked) of the same kinds.
    // `-stacked` puts each series on those before it (grouping stacked).
    let (kind, percent, stacked) = match kind.rsplit_once('-') {
        Some((base @ ("column" | "bar" | "line" | "area"), "percent")) => (base, true, false),
        Some((base @ ("column" | "bar" | "line" | "area"), "stacked")) => (base, false, true),
        _ => (kind, false, false),
    };
    let (plot_kind, dir) = match kind {
        "column" | "combo" | "combo-three" | "combo-column-area" => ("barChart", Some("col")),
        "combo-line-column" | "combo-line-area" => ("lineChart", None),
        "combo-area-line" | "combo-area-column" => ("areaChart", None),
        "bar" => ("barChart", Some("bar")),
        "line" => ("lineChart", None),
        "area" => ("areaChart", None),
        "pie" => ("pieChart", None),
        "doughnut" => ("doughnutChart", None),
        "scatter" => ("scatterChart", None),
        "bubble" => ("bubbleChart", None),
        "radar" | "radar-markers" | "radar-filled" => ("radarChart", None),
        "stock" => ("stockChart", None),
        "waterfall" => ("cx:waterfall", None),
        "funnel" => ("cx:funnel", None),
        "treemap" => ("cx:treemap", None),
        "sunburst" => ("cx:sunburst", None),
        "histogram" | "pareto" => ("cx:clusteredColumn", None),
        "box-whisker" => ("cx:boxWhisker", None),
        _ => return Err(fail("Choose a supported two-dimensional chart type")),
    };
    let combo = matches!(
        kind,
        "combo"
            | "combo-three"
            | "combo-column-area"
            | "combo-line-column"
            | "combo-line-area"
            | "combo-area-line"
            | "combo-area-column"
    );
    if combo && count < 2 && count > 0 {
        return Err(fail(
            "Select at least two values series for a category combination (dc-zjsg)",
        ));
    }
    if kind == "combo-three" && count < 3 && count > 0 {
        return Err(fail(
            "Select at least three values series for column, line and area plots",
        ));
    }
    let pie = matches!(kind, "pie" | "doughnut");
    // One of Excel 2016's charts, whose axes are its own.
    let modern = plot_kind.starts_with("cx:");
    let bubble = kind == "bubble";
    let radar = plot_kind == "radarChart";
    let stock = kind == "stock";
    if pie && count != 1 && count > 0 {
        return Err(fail("Select one values series for a pie or doughnut"));
    }
    let mut axes = if modern {
        ChartAxis::of_2016(plot_kind, kind == "pareto")
    } else if pie {
        Vec::new()
    } else {
        vec![
            ChartAxis {
                id: 1,
                cross_axis: Some(2),
                kind: if kind == "scatter" || bubble { "valAx" } else { "catAx" }.into(),
                auto: kind != "scatter" && !bubble,
                position: Some(if kind == "bar" { "l" } else { "b" }.into()),
                ..Default::default()
            },
            ChartAxis {
                id: 2,
                cross_axis: Some(1),
                kind: "valAx".into(),
                position: Some(if kind == "bar" { "b" } else { "l" }.into()),
                cross_between: Some(if kind == "area" || bubble { "midCat" } else { "between" }.into()),
                ..Default::default()
            },
        ]
    };
    if kind == "scatter" || bubble {
        axes[0].cross_between = Some(if bubble { "midCat" } else { "between" }.into());
    }
    // Excel gives the primary value axes major gridlines, and no others: also not the axis across of a scatter chart.
    let across = (kind == "scatter").then(|| axes[0].id.clone());
    for axis in axes.iter_mut().filter(|axis| axis.kind == "valAx" && !modern && across.as_ref() != Some(&axis.id)) {
        axis.major_gridlines = Some(Default::default());
    }
    if radar {
        // Its spokes.
        axes[0].major_gridlines = Some(Default::default());
    }
    if combo {
        axes.extend(secondary_axes());
    }
    let mut plots = vec![ChartPlot {
        kind: plot_kind.into(),
        bar_direction: dir.map(str::to_owned),
        grouping: (!pie && !modern && !bubble && !radar && !stock && kind != "scatter").then(|| {
            if percent {
                "percentStacked"
            } else if stacked {
                "stacked"
            } else if plot_kind == "barChart" {
                "clustered"
            } else {
                "standard"
            }
            .into()
        }),
        vary_colors: pie,
        show_values: None,
        value_labels_source_linked: false,
        series,
        axis_ids: if pie { Vec::new() } else if modern { axes.iter().map(|axis| axis.id).collect() } else { vec![1, 2] },
        bar_gap: if plot_kind == "barChart" { 150 } else { 0 },
        bar_overlap: if (percent || stacked) && plot_kind == "barChart" { 100 } else { 0 },
        style: radar.then(|| if kind == "radar-filled" { "filled" } else { "marker" }.into()),
        bubble_scale: bubble.then_some(100),
        high_low_lines: stock,
        ..ChartPlot::default()
    }];
    {
        let plot = &mut plots[0];
        plot.up_down_bars = stock && plot.series.len() == 4;
        let unmarked = || Some(calc_doc_model::ChartMarker { symbol: Some("none".into()), ..Default::default() });
        let last = plot.series.len().saturating_sub(1);
        for (at, series) in plot.series.iter_mut().enumerate() {
            if kind == "radar" {
                series.marker = unmarked();
            } else if stock {
                // The closing price is a dot on the line from the lowest to the highest.
                series.marker = if at == last && last == 2 {
                    Some(calc_doc_model::ChartMarker { symbol: Some("dot".into()), size: Some(3), ..Default::default() })
                } else {
                    unmarked()
                };
                series.paint.no_line = true;
                series.paint.width = Some(INTERFACE_LINE);
            }
        }
    }
    if modern {
        modern_looks(&mut plots[0], kind);
    }
    if kind == "combo-three" {
        let area = plots[0].series.pop().unwrap();
        let line = plots[0].series.pop().unwrap();
        for (kind, series, axis_ids) in [
            ("lineChart", line, vec![3, 4]),
            ("areaChart", area, vec![1, 2]),
        ] {
            plots.push(ChartPlot {
                kind: kind.into(),
                grouping: Some("standard".into()),
                series: vec![series],
                axis_ids,
                ..Default::default()
            });
        }
    } else if combo {
        let last = plots[0].series.pop().unwrap();
        let second = match kind {
            "combo-column-area" | "combo-line-area" => "areaChart",
            "combo-line-column" | "combo-area-column" => "barChart",
            _ => "lineChart",
        };
        plots.push(ChartPlot {
            kind: second.into(),
            bar_direction: (second == "barChart").then(|| "col".into()),
            bar_gap: if second == "barChart" { 150 } else { 0 },
            grouping: Some(
                if second == "barChart" {
                    "clustered"
                } else {
                    "standard"
                }
                .into(),
            ),
            series: vec![last],
            axis_ids: vec![3, 4],
            ..Default::default()
        });
    }
    // Excel writes the plots of a two-plot combination as area, bar, line whatever the order they
    // were made in (UI30 P9, UI28 combos); each series keeps its own index and order. The three-plot
    // combination is unmeasured and keeps the order it is made in.
    if plots.len() == 2 {
        plots.sort_by_key(|p| match p.kind.as_str() {
            "areaChart" => 0,
            "barChart" => 1,
            "lineChart" => 2,
            _ => 3,
        });
    }
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let reserved = host
        .model()
        .definitions()
        .all_charts()
        .flat_map(|(_, cs)| cs.iter().map(|c| c.part.clone()))
        .collect::<Vec<_>>();
    let part = host
        .loaded()
        .available_part_name("charts/dnaChart", "xml", &reserved);
    let names = charts
        .iter()
        .map(|c| c.name.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    let name = match new.drawing_id {
        Some(id) => format!("Chart {}", id - 1),
        None => (1u32..)
            .map(|i| format!("Chart {i}"))
            .find(|n| !names.contains(n.as_str()))
            .unwrap(),
    };
    for plot in plots.iter_mut().filter(|plot| plot.kind == "doughnutChart") {
        plot.hole = 50;
    }
    // Excel's object model leaves the looks out, and the chart has Excel's defaults for them. A chart the interface
    // makes states its own.
    let macro_made = !new.styled;
    // The style part of a chart of 2016 holds the looks of its axes.
    for axis in axes.iter_mut().filter(|_| !modern) {
        if macro_made {
            (axis.major_tick, axis.minor_tick) = (Some("out".into()), Some("none".into()));
        } else {
            interface_axis(axis);
        }
    }
    if !macro_made {
        for series in plots.iter_mut().filter(|plot| matches!(plot.kind.as_str(), "pieChart" | "doughnutChart")).flat_map(|plot| &mut plot.series) {
            let (color, width) = (Some("FFFFFF".to_owned()), Some(INTERFACE_SLICE));
            (series.line.color, series.line.width) = (color.clone(), width);
            (series.paint.line, series.paint.width) = (color, width);
        }
        for plot in plots.iter_mut().filter(|plot| plot.kind == "lineChart") {
            plot.markers = true;
            for series in &mut plot.series {
                (series.line.width, series.paint.width) = (Some(INTERFACE_LINE), Some(INTERFACE_LINE));
                series.marker = Some(calc_doc_model::ChartMarker { symbol: Some("none".into()), ..Default::default() });
            }
        }
    }
    if !macro_made {
        for plot in &mut plots {
            let kind = plot.kind.clone();
            plot.series.iter_mut().for_each(|series| interface_points(&kind, series));
        }
    }
    let mut element_text = std::collections::BTreeMap::new();
    let titled = !macro_made && new.title.is_none() && !new.auto_title_deleted;
    if titled || !macro_made && new.title.is_some() {
        let color = (!modern).then(|| INTERFACE_AXIS.to_owned());
        let title = calc_doc_model::ChartTextStyle { size: Some(1400), bold: Some(false), color, ..Default::default() };
        element_text.insert("title".to_owned(), title);
    }
    let area_border = calc_doc_model::ChartBorder {
        color: (!macro_made).then(|| INTERFACE_GRID.into()),
        width: (!macro_made).then_some(INTERFACE_HAIRLINE),
        ..Default::default()
    };
    charts.push(Chart {
        shapes: Vec::new(),
        edit_as: None,
        kept_formulas: Vec::new(),
        settings: Default::default(),
        looks: calc_doc_model::ChartLooks { titled, title_bold: macro_made && !modern, na_as_blank: true, ..Default::default() },
        part,
        name,
        description: None,
        hidden: false,
        prints: true,
        locked: true,
        anchor: new.anchor,
        drawing_id: new.drawing_id,
        lang: Some(host.run_language()),
        unique_next: new.unique_start,
        title: new.title,
        title_formula: None,
        made: true,
        followed_edits: 0,
        copy_of: None,
        auto_title_deleted: new.auto_title_deleted,
        plot_visible_only: true,
        legend: match kind {
            // Excel 2016's charts have theirs on top, and only where their colors say something.
            "waterfall" | "treemap" => new.legend.then(|| "t".into()),
            _ if modern => None,
            _ if new.styled && kind.starts_with("radar") => new.legend.then(|| "t".into()),
            _ if new.styled => new.legend.then(|| "b".into()),
            _ => new.legend.then(|| "r".into()),
        },
        plots,
        axes,
        // The charts of 2016 have their texts' look in a part of its own.
        text_style: if macro_made || modern {
            Default::default()
        } else {
            calc_doc_model::ChartTextStyle { size: Some(900), color: Some(INTERFACE_AXIS.into()), ..Default::default() }
        },
        element_text,
        area_fill: None,
        area_paint: Default::default(),
        plot_paint: Default::default(),
        data_table: None,
        plot_fill: None,
        area_border,
        plot_border: Default::default(),
        element_text_complex: Default::default(),
        element_paint: Default::default(),
        element_turn: Default::default(),
        element_place: Default::default(),
        legend_hidden: Default::default(),
    });
    host.loaded()
        .check_chart_set_on(sheet, &charts, is_chart_sheet(host, sheet))
        .map_err(|e| e.to_string())?;
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}

pub(crate) const FILE_HELD_FRAME_OWNER: &str = "dc-oxh8w.59";

/// Name and place a chart frame: one made in this session, or one the file holds (its stored frame is patched on save).
pub(crate) fn prepare_frame(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    name: Option<String>,
    place: Option<[crate::Points; 4]>,
) -> Result<Vec<crate::CellEdit>, String> {
    use calc_doc_model::ChartAnchor;
    let fail = |s: &str| format!("{s} (dc-piw0)");
    if revision != host.revision().get() {
        return Err(fail("The workbook changed; read the chart again"));
    }
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let index = charts
        .iter()
        .position(|c| c.part == part)
        .ok_or_else(|| fail("The chart no longer exists"))?;
    // The saver patches a stored frame's name and anchor in place, keeping its anchor kind. Excel's answer for a
    // one-cell or absolute stored anchor is unmeasured, so those keep refusing a new place.
    if file_held(host, part)
        && place.is_some()
        && !matches!(charts[index].anchor, ChartAnchor::TwoCell { .. })
    {
        return Err(format!(
            "A chart the file holds with a one-cell or absolute anchor keeps its place ({FILE_HELD_FRAME_OWNER})"
        ));
    }
    if let Some(name) = name {
        // Excel takes any text, one another chart or a shape already carries included (ww22 Frame.duplicate-*).
        if name.is_empty() || name.chars().count() > 255 {
            return Err(fail("Use a chart name of 1 to 255 characters"));
        }
        charts[index].name = name;
    }
    if let Some([left, top, width, height]) = place {
        let [left, top, width, height] = [left, top, width, height].map(|p| p.get());
        if ![left, top, width, height]
            .into_iter()
            .all(|v| v.is_finite() && (0.0..=1.0e7).contains(&v))
            || width < 0.0
            || height < 0.0
        {
            return Err(fail("Use a position and a size on the worksheet"));
        }
        // Excel writes a macro's chart as a two-cell anchor (dc-piw0 Q0).
        let anchor = ChartAnchor::TwoCell {
            from: host.point_at(sheet, left, top),
            to: host.point_at(sheet, left + width, top + height),
        };
        charts[index].anchor = crate::shapes::stated_anchor(host, sheet, anchor, &charts[index]).map_err(|reason| fail(&reason))?;
    }
    host.loaded()
        .check_chart_set_on(sheet, &charts, is_chart_sheet(host, sheet))
        .map_err(|e| e.to_string())?;
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}

pub(crate) fn prepare_frame_visible(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    visible: bool,
) -> Result<Vec<crate::CellEdit>, String> {
    let fail = |s: &str| format!("{s} (dc-oxh8w.3)");
    if revision != host.revision().get() {
        return Err(fail("The workbook changed; read the chart again"));
    }
    editable(host, sheet, &fail)?;
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let chart = charts
        .iter_mut()
        .find(|c| c.part == part)
        .ok_or_else(|| fail("The chart no longer exists"))?;
    let hidden = !visible;
    if chart.hidden == hidden {
        return Ok(Vec::new());
    }
    chart.hidden = hidden;
    host.loaded()
        .check_chart_set_on(sheet, &charts, is_chart_sheet(host, sheet))
        .map_err(|e| e.to_string())?;
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}

pub(crate) fn prepare_description(host: &HostState, sheet: SheetId, part: &str, text: &str) -> Result<Vec<crate::CellEdit>, String> {
    editable(host, sheet, &|reason: &str| reason.to_owned())?;
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let chart = charts.iter_mut().find(|chart| chart.part == part).ok_or("The chart no longer exists")?;
    let description = Some(text.to_owned()).filter(|text| !text.is_empty());
    if chart.description == description {
        return Ok(Vec::new());
    }
    chart.description = description;
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}

pub(crate) fn prepare_plot_visible_only(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    visible_only: bool,
) -> Result<Vec<crate::CellEdit>, String> {
    prepare_properties(host, sheet, revision, part, None, false, None)?;
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let chart = charts
        .iter_mut()
        .find(|c| c.part == part)
        .ok_or("The chart is unavailable (dc-oxh8w.3)")?;
    if chart.plots.iter().any(|plot| plot.kind.starts_with("cx:")) {
        return Err("The chart source visibility setting needs a classic chart (dc-oxh8w.3)".into());
    }
    if chart.plot_visible_only == visible_only {
        return Ok(Vec::new());
    }
    chart.plot_visible_only = visible_only;
    host.loaded()
        .check_chart_properties(sheet, chart)
        .map_err(|e| e.to_string())?;
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}

pub(crate) fn prepare_axis_visible(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    axis_id: u32,
    visible: bool,
    position: Option<String>,
) -> Result<Vec<crate::CellEdit>, String> {
    prepare_properties(host, sheet, revision, part, None, false, None)?;
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let chart = charts
        .iter_mut()
        .find(|c| c.part == part)
        .ok_or("The chart is unavailable (dc-oxh8w.3)")?;
    let axis = chart
        .axes
        .iter_mut()
        .find(|a| a.id == axis_id)
        .ok_or("The axis is unavailable (dc-oxh8w.3)")?;
    let deleted = !visible;
    let next_pos = position.or_else(|| axis.position.clone());
    if axis.deleted == deleted && axis.position == next_pos {
        return Ok(Vec::new());
    }
    axis.deleted = deleted;
    axis.position = next_pos;
    host.loaded()
        .check_chart_properties(sheet, chart)
        .map_err(|e| e.to_string())?;
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}

pub(crate) fn prepare_series_filtered(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    series_place: u32,
    filtered: bool,
) -> Result<Vec<crate::CellEdit>, String> {
    prepare_properties(host, sheet, revision, part, None, false, None)?;
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let chart = charts
        .iter_mut()
        .find(|c| c.part == part)
        .ok_or("The chart is unavailable (dc-oxh8w.3)")?;
    let series = chart
        .plots
        .iter_mut()
        .flat_map(|p| p.series.iter_mut())
        .nth(series_place as usize)
        .ok_or("The series is unavailable (dc-oxh8w.3)")?;
    if series.filtered == filtered {
        return Ok(Vec::new());
    }
    series.filtered = filtered;
    host.loaded()
        .check_chart_properties(sheet, chart)
        .map_err(|e| e.to_string())?;
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}

/// Legend placement is an authored property, validated and saved through the retained chart route.
pub(crate) fn prepare_legend(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    position: &str,
) -> Result<Vec<crate::CellEdit>, String> {
    prepare_properties(host, sheet, revision, part, None, false, None)?;
    if !matches!(position, "l" | "r" | "t" | "b" | "tr") {
        return Err("Choose Left, Right, Top, Bottom or Top right (dc-zjsg)".into());
    }
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let chart = charts
        .iter_mut()
        .find(|c| c.part == part)
        .ok_or("The chart is unavailable (dc-zjsg)")?;
    chart.legend = Some(position.into());
    host.loaded()
        .check_chart_properties(sheet, chart)
        .map_err(|e| e.to_string())?;
    if charts == host.model().definitions().charts(sheet) {
        return Ok(Vec::new());
    }
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}

/// Series colour editing uses the retained DrawingML writer; an empty colour restores inheritance.
#[allow(clippy::too_many_arguments)]
/// A series' data labels (dc-oxh8w.18): the retained writer saves `c:dLbls`. The cells that `labels` name are those of now.
pub(crate) fn prepare_series_labels(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    plot: u32,
    series: u32,
    labels: Option<calc_doc_model::ChartLabels>,
) -> Result<Vec<crate::CellEdit>, String> {
    prepare_properties(host, sheet, revision, part, None, false, None)?;
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let chart = charts
        .iter_mut()
        .find(|c| c.part == part)
        .ok_or("The chart is unavailable")?;
    let mut changed = host.current_chart(sheet, chart).into_owned();
    let plot = changed
        .plots
        .get_mut(plot as usize)
        .ok_or("The plot is unavailable")?;
    if !matches!(
        plot.kind.as_str(),
        "barChart" | "lineChart" | "areaChart" | "pieChart" | "doughnutChart" | "scatterChart" | "radarChart" | "bubbleChart" | "ofPieChart"
    ) {
        return Err("Data labels of this chart type are not modelled (dc-zjsg)".into());
    }
    let series = plot
        .series
        .iter_mut()
        .find(|s| s.index == series)
        .ok_or("The series is unavailable")?;
    if series.labels == labels {
        return Ok(Vec::new());
    }
    // The writer states every part of a label, so a reopened series reads as not the simple value-only form.
    series.show_values = labels.as_ref().map(|_| false);
    series.value_labels_source_linked = false;
    series.labels = labels;
    *chart = host.stored_chart(sheet, chart, changed)?;
    host.loaded()
        .check_chart_properties(sheet, chart)
        .map_err(|e| e.to_string())?;
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}
/// `ChartArea.Interior.Color` and its kin: the fill of the chart area or the plot area (dc-oxh8w.31).
pub(crate) fn prepare_area_style(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    plot_area: bool,
    fill: Option<String>,
) -> Result<Vec<crate::CellEdit>, String> {
    prepare_properties(host, sheet, revision, part, None, false, None)?;
    let fill = fill.map(|s| {
        s.trim()
            .strip_prefix('#')
            .unwrap_or(s.trim())
            .to_ascii_uppercase()
    });
    if fill
        .as_ref()
        .is_some_and(|s| s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err("Use a six-digit RGB colour (dc-zjsg)".into());
    }
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let chart = charts
        .iter_mut()
        .find(|c| c.part == part)
        .ok_or("The chart is unavailable")?;
    let (slot, paint) = if plot_area {
        (&mut chart.plot_fill, &mut chart.plot_paint)
    } else {
        (&mut chart.area_fill, &mut chart.area_paint)
    };
    let painted = paint.fill.is_some() || paint.gradient.is_some() || paint.no_fill;
    if *slot == fill && (fill.is_some() || !painted) {
        return Ok(Vec::new());
    }
    if fill.is_none() {
        // The fill the file states goes, not only the color that was read of it.
        (paint.fill, paint.gradient, paint.alpha, paint.no_fill) = (None, None, None, false);
    }
    *slot = fill;
    host.loaded()
        .check_chart_properties(sheet, chart)
        .map_err(|e| e.to_string())?;
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}
/// `ChartArea.Border` and `PlotArea.Border`: the outline of the chart area or the plot area (dc-oxh8w.61).
pub(crate) fn prepare_area_border(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    plot_area: bool,
    border: calc_doc_model::ChartBorder,
) -> Result<Vec<crate::CellEdit>, String> {
    prepare_properties(host, sheet, revision, part, None, false, None)?;
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let chart = charts
        .iter_mut()
        .find(|c| c.part == part)
        .ok_or("The chart is unavailable")?;
    let (slot, paint) = if plot_area {
        (&mut chart.plot_border, &mut chart.plot_paint)
    } else {
        (&mut chart.area_border, &mut chart.area_paint)
    };
    if *slot == border {
        return Ok(Vec::new());
    }
    if border == Default::default() {
        (paint.line, paint.no_line) = (None, false);
    }
    *slot = border;
    host.loaded()
        .check_chart_properties(sheet, chart)
        .map_err(|e| e.to_string())?;
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}
pub(crate) fn prepare_series_style(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    plot: u32,
    series: u32,
    fill: Option<String>,
) -> Result<Vec<crate::CellEdit>, String> {
    prepare_properties(host, sheet, revision, part, None, false, None)?;
    let fill = fill
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("automatic"))
        .map(|s| s.strip_prefix('#').unwrap_or(&s).to_ascii_uppercase());
    if fill
        .as_ref()
        .is_some_and(|s| s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err("Use a six-digit RGB colour, or Automatic (dc-zjsg)".into());
    }
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let chart = charts
        .iter_mut()
        .find(|c| c.part == part)
        .ok_or("The chart is unavailable")?;
    let plot = chart
        .plots
        .get_mut(plot as usize)
        .ok_or("The plot is unavailable")?;
    if !matches!(
        plot.kind.as_str(),
        "barChart" | "lineChart" | "areaChart" | "pieChart" | "doughnutChart" | "scatterChart"
            | "bar3DChart" | "line3DChart" | "area3DChart" | "pie3DChart"
    ) {
        return Err("Series colours for this chart type are not modelled (dc-zjsg)".into());
    }
    let series = plot
        .series
        .iter_mut()
        .find(|s| s.index == series)
        .ok_or("The series is unavailable")?;
    if series.fill == fill {
        return Ok(Vec::new());
    }
    series.fill = fill.clone();
    // What the file painted it with no longer counts.
    (series.paint.fill, series.paint.no_fill) = (None, false);
    // The writer paints a stated outline colour with the series colour; the model says the same.
    if let (Some(fill), Some(_)) = (fill, series.line.color.as_ref())
        && !series.line.none
    {
        series.line.color = Some(fill);
    }
    host.loaded()
        .check_chart_properties(sheet, chart)
        .map_err(|e| e.to_string())?;
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}

/// `Series.Border`: the outline of one series (dc-oxh8w.67).
pub(crate) fn prepare_series_border(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    plot: u32,
    series: u32,
    border: calc_doc_model::ChartBorder,
) -> Result<Vec<crate::CellEdit>, String> {
    prepare_properties(host, sheet, revision, part, None, false, None)?;
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let chart = charts
        .iter_mut()
        .find(|c| c.part == part)
        .ok_or("The chart is unavailable")?;
    let plot = chart
        .plots
        .get_mut(plot as usize)
        .ok_or("The plot is unavailable")?;
    let series = plot
        .series
        .iter_mut()
        .find(|s| s.index == series)
        .ok_or("The series is unavailable")?;
    if series.line == border {
        return Ok(Vec::new());
    }
    series.line = border;
    (series.paint.line, series.paint.no_line) = (None, false);
    host.loaded()
        .check_chart_properties(sheet, chart)
        .map_err(|e| e.to_string())?;
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}

pub(crate) fn prepare_text_style(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    mut style: calc_doc_model::ChartTextStyle,
) -> Result<Vec<crate::CellEdit>, String> {
    prepare_properties(host, sheet, revision, part, None, false, None)?;
    style.color = style
        .color
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("automatic"));
    style.family = style
        .family
        .filter(|s| !s.eq_ignore_ascii_case("automatic"));
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let chart = charts
        .iter_mut()
        .find(|c| c.part == part)
        .ok_or("The chart is unavailable")?;
    if style
        .color
        .as_ref()
        .zip(chart.text_style.color.as_ref())
        .is_some_and(|(new, old)| {
            new.strip_prefix('#')
                .unwrap_or(new)
                .eq_ignore_ascii_case(old)
        })
    {
        style.color = chart.text_style.color.clone();
    } else if style.color != chart.text_style.color {
        style.color = style
            .color
            .map(|s| s.strip_prefix('#').unwrap_or(&s).to_ascii_uppercase());
    }
    if chart.text_style == style {
        return Ok(Vec::new());
    }
    chart.text_style = style;
    host.loaded()
        .check_chart_properties(sheet, chart)
        .map_err(|e| e.to_string())?;
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}

pub(crate) fn prepare_element_text_style(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    part: &str,
    target: &str,
    mut style: calc_doc_model::ChartTextStyle,
) -> Result<Vec<crate::CellEdit>, String> {
    prepare_properties(host, sheet, revision, part, None, false, None)?;
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let chart = charts
        .iter_mut()
        .find(|c| c.part == part)
        .ok_or("The chart is unavailable")?;
    let valid = match target {
        "title" => chart.title.is_some() || chart.title_formula.is_some() || chart.automatic_title(),
        "legend" => chart.legend.is_some(),
        _ => target
            .strip_prefix("axis:")
            .and_then(|s| s.parse::<u32>().ok())
            .is_some_and(|id| {
                target == format!("axis:{id}")
                    && chart.axes.iter().filter(|a| a.id == id).count() == 1
            }),
    };
    if chart.element_text_complex.contains(target) {
        return Err(
            "Editing chart text with several runs or paragraphs is not modelled (dc-zjsg)".into(),
        );
    }
    if !valid {
        return Err("Choose an existing title, legend or axis (dc-zjsg)".into());
    }
    style.color = style
        .color
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("automatic"));
    style.family = style
        .family
        .filter(|s| !s.eq_ignore_ascii_case("automatic"));
    let empty = calc_doc_model::ChartTextStyle::default();
    let before = chart.element_text.get(target).unwrap_or(&empty);
    if style
        .color
        .as_ref()
        .zip(before.color.as_ref())
        .is_some_and(|(new, old)| {
            new.strip_prefix('#')
                .unwrap_or(new)
                .eq_ignore_ascii_case(old)
        })
    {
        style.color = before.color.clone();
    } else if style.color != before.color {
        style.color = style
            .color
            .map(|s| s.strip_prefix('#').unwrap_or(&s).to_ascii_uppercase());
    }
    if *before == style {
        return Ok(Vec::new());
    }
    if style == empty {
        chart.element_text.remove(target);
    } else {
        chart.element_text.insert(target.into(), style);
    }
    host.loaded()
        .check_chart_properties(sheet, chart)
        .map_err(|e| e.to_string())?;
    Ok(vec![crate::CellEdit::Charts { sheet, charts }])
}

/// One bin of a histogram: the values from `low` to `high` (closed on the right unless `closed_left`; the first bin
/// closed at its low end too, the last of a left-closed set at its high end), or, for the underflow bin, at or below
/// `high`, and for the overflow bin above `low`.
#[derive(Clone, Debug, PartialEq)]
pub struct Bin {
    /// Lower edge of the bin.
    pub low: f64,
    /// Upper edge of the bin.
    pub high: f64,
    /// Number of observations assigned to the bin.
    pub count: usize,
    /// Whether this is the special bin below the regular bins.
    pub underflow: bool,
    /// Whether this is the special bin above the regular bins.
    pub overflow: bool,
}

/// The bins Excel's histogram counts `values` into (dc-zjsg.6): bins of `cx:binSize`, or `cx:binCount` of them over
/// the range, else Scott's normal reference rule (width 3.5 s / n^(1/3) at two digits, s the sample standard deviation) from the
/// smallest value; with an underflow value a first bin for the values at or below it (below it, left-closed) and
/// with an overflow value a last bin for those above it (at or above).
pub fn histogram_bins(values: &[f64], binning: Option<&calc_doc_model::Binning>) -> Vec<Bin> {
    let v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return Vec::new();
    }
    let number = |s: &Option<String>| {
        s.as_deref()
            .and_then(|t| t.trim().parse::<f64>().ok())
            .filter(|x| x.is_finite())
    };
    let default = calc_doc_model::Binning::default();
    let binning = binning.unwrap_or(&default);
    let left = binning.closed_left;
    let (under, over) = (number(&binning.underflow), number(&binning.overflow));
    let n = v.len() as f64;
    let (min, max) = v
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
            (a.min(*x), b.max(*x))
        });
    let below = |x: f64, u: f64| if left { x < u } else { x <= u };
    let above = |x: f64, o: f64| if left { x >= o } else { x > o };
    let central: Vec<f64> = v
        .iter()
        .copied()
        .filter(|x| !under.is_some_and(|u| below(*x, u)) && !over.is_some_and(|o| above(*x, o)))
        .collect();
    let (lo, hi) = (under.unwrap_or(min), over.unwrap_or(max));
    let width = number(&binning.size).filter(|w| *w > 0.0).or_else(|| {
        let count = number(&binning.count).filter(|c| *c >= 1.0)?;
        Some((hi - lo) / count.floor()).filter(|w| *w > 0.0)
    });
    let width = width.unwrap_or_else(|| {
        let mean = v.iter().sum::<f64>() / n;
        let s = if v.len() > 1 {
            (v.iter().map(|x| (x - mean).whole_power(2)).sum::<f64>() / (n - 1.0)).sqrt()
        } else {
            0.0
        };
        let w = 3.5 * s / libm::cbrt(n);
        // Its first two digits, rounded: 16.54 is 17 and 4.919 is 4.9. Values without a spread get 5 (Excel 16.0.20625,
        // dc-zjsg.6).
        let unit = power_of_ten((libm::log10(w).floor() as i32).saturating_sub(1));
        if w > 0.0 { (w / unit).round() * unit } else { 5.0 }
    });
    let bins =
        match number(&binning.count).filter(|c| *c >= 1.0 && number(&binning.size).is_none()) {
            Some(c) => c.floor() as usize,
            None => (((hi - lo) / width) - 1e-9).ceil().max(1.0) as usize,
        }
        .min(100_000);
    let mut out: Vec<Bin> = (0..bins)
        .map(|k| Bin {
            low: lo + k as f64 * width,
            high: lo + (k + 1) as f64 * width,
            count: 0,
            underflow: false,
            overflow: false,
        })
        .collect();
    for x in central {
        let steps = (x - lo) / width;
        let k = if left {
            (steps + 1e-9).floor()
        } else {
            (steps - 1e-9).ceil() - 1.0
        };
        out[(k.max(0.0) as usize).min(bins - 1)].count += 1;
    }
    if let Some(u) = under {
        let count = v.iter().filter(|x| below(**x, u)).count();
        out.insert(
            0,
            Bin {
                low: f64::NEG_INFINITY,
                high: u,
                count,
                underflow: true,
                overflow: false,
            },
        );
    }
    if let Some(o) = over {
        let count = v.iter().filter(|x| above(**x, o)).count();
        out.push(Bin {
            low: o,
            high: f64::INFINITY,
            count,
            underflow: false,
            overflow: true,
        });
    }
    out
}

#[cfg(test)]
mod power_tests {
    use super::{axis, power_of_ten, powers_around};

    /// The quotient of two logarithms puts 1000 below 10^3, and a system's own functions differ in such last bits.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_mnq7u__a_whole_power_is_its_own_bound_on_every_system() {
        for base in [2.0f64, 3.0, 5.0, 10.0, 16.0] {
            let mut exact = base;
            while exact * base < 9e15 {
                assert_eq!(powers_around(exact, base), (exact, exact), "{exact} by {base}");
                assert_eq!(powers_around(exact.next_down(), base), (exact / base, exact), "below {exact} by {base}");
                assert_eq!(powers_around(exact.next_up(), base), (exact, exact * base), "above {exact} by {base}");
                exact *= base;
            }
        }
        for power in -300..=300 {
            let ten = power_of_ten(power);
            assert_eq!(libm::log10(ten), f64::from(power));
            assert_eq!(ten, format!("1e{power}").parse::<f64>().unwrap());
        }
        assert_eq!(axis(0.0, 8000.0), (0.0, 9000.0, 1000.0));
    }
}

#[cfg(test)]
mod bubble_axis_tests {
    use super::{AxisFit, fitted_axis};

    /// Excel 16.0.20625, 23 December 2026: three bubbles of size 1 with X = Y in the default chart, at the bubble
    /// scales 50, 100, 200 and 300. X and Y are alike unless both are given.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_zjsg_6__the_axes_of_a_bubble_chart_have_the_room_excel_gives_them() {
        type Axis = (f64, f64, f64);
        let same = |axis: Axis| [axis, axis];
        let table: [((f64, f64), [[Axis; 2]; 4]); 6] = [
            ((10., 30.), [same((0., 35., 5.)), same((0., 35., 5.)), same((0., 40., 5.)), [(-10., 50., 10.), (-5., 45., 5.)]]),
            ((-5., 5.), [same((-6., 6., 2.)), same((-8., 8., 2.)), same((-10., 10., 2.)), [(-10., 10., 5.), (-10., 10., 2.)]]),
            ((90., 100.), [same((88., 102., 2.)), same((88., 102., 2.)), same((86., 104., 2.)), [(85., 105., 5.), (84., 106., 2.)]]),
            ((1., 3.), [same((0., 3.5, 0.5)), same((0., 3.5, 0.5)), same((0., 4., 0.5)), [(-1., 5., 1.), (-0.5, 4.5, 0.5)]]),
            ((0., 100.), [same((-20., 120., 20.)), same((-20., 120., 20.)), same((-40., 140., 20.)), [(-50., 150., 50.), (-60., 160., 20.)]]),
            ((100., 900.), [
                [(0., 1000., 200.), (0., 1000., 100.)],
                same((-200., 1200., 200.)),
                same((-200., 1200., 200.)),
                same((-400., 1400., 200.)),
            ]),
        ];
        for ((low, high), scales) in table {
            for (scale, axes) in [50., 100., 200., 300.].into_iter().zip(scales) {
                for (across, expected) in [true, false].into_iter().zip(axes) {
                    let fit = AxisFit::for_bubbles(Some((360., 216.)), 10., scale, across);
                    assert_eq!(fitted_axis(low, high, fit), expected, "{low} to {high} at {scale}, across: {across}");
                }
            }
        }
    }
}

#[cfg(test)]
mod histogram_tests {
    use super::histogram_bins;
    use calc_doc_model::Binning;

    fn counts(values: &[f64], binning: Option<&Binning>) -> Vec<usize> {
        histogram_bins(values, binning)
            .iter()
            .map(|b| b.count)
            .collect()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn bins_by_size_closed_right_or_left() {
        let values = [1.0, 2.0, 2.0, 3.0, 3.0, 3.0, 4.0, 5.0];
        let size = |left| Binning {
            size: Some("2".into()),
            closed_left: left,
            ..Binning::default()
        };
        assert_eq!(counts(&values, Some(&size(false))), [6, 2]);
        assert_eq!(counts(&values, Some(&size(true))), [3, 5]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn bins_by_count_and_with_under_and_overflow() {
        let values = [1.0, 2.0, 2.0, 3.0, 3.0, 3.0, 4.0, 5.0];
        let count = Binning {
            count: Some("4".into()),
            ..Binning::default()
        };
        assert_eq!(counts(&values, Some(&count)), [3, 3, 1, 1]);
        let outer = Binning {
            size: Some("1".into()),
            underflow: Some("2".into()),
            overflow: Some("4".into()),
            ..Binning::default()
        };
        let bins = histogram_bins(&values, Some(&outer));
        assert_eq!(
            bins.iter().map(|b| b.count).collect::<Vec<_>>(),
            [3, 3, 1, 1]
        );
        assert!(bins[0].underflow && bins[3].overflow);
    }

    /// Excel 16.0.20625 (dc-zjsg.6): values, the width of their bins and how many values each holds.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn automatic_bins_follow_scotts_rule() {
        let count = |from: i32, to: i32| (from..=to).map(f64::from).collect::<Vec<_>>();
        let cases: [(Vec<f64>, f64, &[usize]); 15] = [
            (count(1, 10), 4.9, &[5, 5]),
            (count(1, 20), 7.6, &[8, 8, 4]),
            (count(1, 100), 22., &[23, 22, 22, 22, 11]),
            (count(1, 10).iter().map(|x| x / 10.).collect(), 0.49, &[5, 5]),
            (count(-5, 5), 5.2, &[6, 5]),
            (count(1, 12).iter().map(|x| x * x).collect(), 74., &[8, 4]),
            (count(1, 30).iter().map(|x| x * x * x).collect(), 9200., &[20, 6, 4]),
            (count(0, 14).iter().map(|x| 2. + x * x / 1000.).collect(), 0.092, &[10, 4, 1]),
            (vec![1., 2.], 2., &[2]),
            (vec![0., 100.], 200., &[2]),
            (vec![3., 3., 3.], 5., &[3]),
            (vec![7.], 5., &[1]),
            (vec![1., 2., 2., 3., 9.], 6.6, &[4, 1]),
            (vec![1., 2., 2., 3., 20.], 17., &[4, 1]),
            (vec![5., 7., 1., 3.], 5.7, &[3, 1]),
        ];
        for (values, width, held) in cases {
            let bins = histogram_bins(&values, None);
            assert_eq!(bins.iter().map(|b| b.count).collect::<Vec<_>>(), held, "{values:?}");
            for (at, bin) in bins.iter().enumerate() {
                let low = values.iter().copied().fold(f64::INFINITY, f64::min) + at as f64 * width;
                assert!((bin.low - low).abs() < 1e-9 * width && (bin.high - low - width).abs() < 1e-9 * width, "{bin:?}");
            }
        }
    }

    /// Excel 16.0.20625 through VBA, seven series and an accent of FF0000 (dc-qmzzl).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn automatic_series_colours_go_round_the_accents_from_darker_to_lighter() {
        let accents = ["156082", "E97132", "196B24", "0F9ED5", "A02B93", "4EA72E"].map(String::from);
        let colours = |count| (0..count).map(|i| super::automatic_colour(&accents, i, count)).collect::<Vec<_>>();
        assert_eq!(colours(7), ["115472", "CE632B", "155E1F", "0C8BBC", "8D2582", "449328", "8599AA"]);
        assert_eq!(colours(6), colours(7)[..6]);
        assert_eq!(colours(5), accents[..5]);
        let red = ["FF0000", "E97132", "196B24", "0F9ED5", "A02B93", "4EA72E"].map(String::from);
        assert_eq!(super::automatic_colour(&red, 0, 7), "E20000");
        // Twelve, read off Excel's picture: the second round is the accents themselves.
        assert_eq!(colours(12)[..6], ["0F4E6A", "C05C27", "13571C", "0A82B0", "832279", "3F8924"]);
        assert_eq!(colours(12)[6..], accents);
        assert_eq!(colours(13)[6..12], accents);
        // The rounds answer each other from the two ends for any count.
        assert_eq!(colours(24)[0], super::automatic_colour(&accents, 0, 29));
        assert_eq!(colours(40).len(), 40);
    }
}
