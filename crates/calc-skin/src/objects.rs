//! Neutral drawing and control records for worksheet views.

use crate::grid::{Area, Key};
use crate::{ChartImage, RawValue, SourceRef};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorksheetObjects {
    pub charts: Vec<ChartObject>,
    /// Hidden charts retain their zero-based drawing order and name for selection only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_charts: Vec<(usize, String)>,
    pub drawings: Vec<DrawingObject>,
    pub sparklines: Vec<SparklineObject>,
    pub controls: Vec<FormControlObject>,
    /// Zero-based order, drawing ID and name of controls omitted from the visible control views.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_controls: Vec<(usize, u32, String)>,
    pub unread_charts: usize,
    pub unread_drawings: usize,
    /// The zoom in percent of a chart sheet that is shown at its own size. Without it a chart sheet fits its window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart_zoom: Option<u16>,
    /// The notes that stand open on the sheet, whatever part of it is shown. New in 1.84.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open_notes: Vec<crate::OpenNote>,
}

/// Worksheet geometry in pixels at 100% zoom.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum ObjectFrame {
    Cells {
        from: ObjectCorner,
        to: ObjectCorner,
    },
    Sized {
        from: ObjectCorner,
        width: f64,
        height: f64,
    },
    Absolute {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObjectCorner {
    pub cell: Key,
    pub dx: f64,
    pub dy: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChartObject {
    pub source: SourceRef,
    pub frame: ObjectFrame,
    pub image: ChartImage,
    pub data: ChartData,
    /// Its place among the sheet's charts and drawings, from the bottom to the top.
    #[serde(default)]
    pub layer: u32,
    /// Its alternative text. New in 1.58.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// What the Chart Design tab shows of it. New in 1.41.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub design: Option<Box<ChartFacts>>,
    /// The shadow around it. New in 1.106.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<crate::ShapeShadow>,
}

/// The parts of a chart as the Chart Design tab names them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartFacts {
    /// Its kind, where Insert > Charts offers that.
    pub kind: Option<crate::ChartChoice>,
    pub title: Option<String>,
    /// The cells its series, names and categories come from, and whether the series run along rows.
    pub source: Option<Area>,
    pub by_rows: bool,
    pub horizontal: Option<ChartAxisFacts>,
    pub vertical: Option<ChartAxisFacts>,
    pub legend: Option<crate::LegendPlace>,
    /// Where the values of its first series stand.
    pub labels: Option<crate::LabelPlace>,
    /// The places its labels can have beside [`crate::LabelPlace::Automatic`].
    pub label_places: Vec<crate::LabelPlace>,
    /// Its series in their order. New in 1.52.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub series: Vec<ChartSeriesFacts>,
    /// The lines it can have beside none, and those it has, where it has one of these. New in 1.58.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub line_choices: Vec<crate::ChartLines>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<crate::ChartLines>,
    /// Whether it has up/down bars, or none where it cannot have them. New in 1.58.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up_down_bars: Option<bool>,
    /// What it shows of error bars, or none where it cannot have them. New in 1.58.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_bars: Option<ErrorBarFacts>,
    /// The table of the numbers under it, or none where its kind cannot have one. New in 1.58.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_table: Option<DataTableFacts>,
    /// Its axes that are drawn. New in 1.98.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub axes: Vec<ChartAxisName>,
    /// The cell that the title shows, as `=Sheet1!$A$1`. New in 1.103.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_formula: Option<String>,
    /// How its texts look, by the part. The chart itself stands for the text that says nothing else. New in 1.105.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<ChartFont>,
    /// How its parts are drawn that Format Chart Element changes. New in 1.108.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub looks: Vec<ChartPartLook>,
    /// The legend lies over the plot, which then leaves it no room. New in 1.108.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub legend_over: bool,
}

/// How a part of a chart is drawn. New in 1.108.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartPartLook {
    /// The part, or none for the chart itself.
    pub part: Option<crate::ChartPart>,
    /// Its inside, or none for a part that is only a line.
    pub fill: Option<PartColor>,
    /// Its line or outline.
    pub line: PartColor,
    /// How wide that is in points, or none where the chart does not say.
    pub width: Option<String>,
    /// How it is broken into dashes, or none for a way that [`crate::LineDash`] does not have.
    pub dash: Option<crate::LineDash>,
}

/// The color of a part of a chart. New in 1.108.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartColor {
    /// What the chart's style gives it.
    Automatic,
    None,
    Solid([u8; 3]),
    /// Colors that run into each other, a pattern, or a color that is not known.
    Other,
}

/// How the text of a part of a chart looks. New in 1.105.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartFont {
    /// The part, or none for the chart itself.
    pub part: Option<crate::ChartPart>,
    pub look: crate::TextLook,
}

/// An axis as [`crate::ChartPart`] names it. New in 1.98.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartAxisName {
    pub id: u32,
    /// As Excel lists it: `Horizontal (Category) Axis`, `Secondary Vertical (Value) Axis`.
    pub name: String,
    pub title: Option<String>,
    /// The cell that the title shows, as `=Sheet1!$A$1`. New in 1.103.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_formula: Option<String>,
    /// How it counts, of an axis whose settings can be changed. New in 1.100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<Box<ChartAxisFormat>>,
    /// The gridlines that start at it. New in 1.105.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub major_gridlines: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub minor_gridlines: bool,
}

/// How an axis counts and what stands beside it. Numbers are texts, and what is not there is automatic. New in 1.100.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartAxisFormat {
    /// It counts values. The numbers below are for such an axis, `label_every` for one of names.
    pub values: bool,
    pub minimum: Option<String>,
    pub maximum: Option<String>,
    pub major: Option<String>,
    pub minor: Option<String>,
    /// The scale is logarithmic, with this base.
    pub log_base: Option<String>,
    pub reversed: bool,
    /// Its labels count in these: `thousands`, `millions` and the other names of a file, or a number.
    pub unit: Option<String>,
    pub major_marks: AxisMarks,
    pub minor_marks: AxisMarks,
    pub labels: AxisLabels,
    /// The number format of its labels, or none for that of the cells.
    pub number_format: Option<String>,
    /// One label for so many names.
    pub label_every: Option<u32>,
    /// Its first and last value and the steps between as it is drawn now. An edit leaves these out.
    pub drawn: Option<[String; 3]>,
}

/// The tick marks of an axis. New in 1.100.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AxisMarks {
    #[default]
    None,
    Inside,
    Outside,
    Cross,
}

/// Where the labels of an axis stand: beside it, or at an end of the other axis. New in 1.100.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AxisLabels {
    #[default]
    Beside,
    Low,
    High,
    None,
}

/// The data table of a chart. New in 1.58.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DataTableFacts {
    None,
    /// With a key of each series beside its name.
    LegendKeys,
    NoLegendKeys,
}

/// The error bars of a chart. New in 1.58.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorBarFacts {
    None,
    /// Every series has these.
    All(crate::ErrorBars),
    /// The series differ, or have bars of their own.
    Other,
}

/// One series of a chart as Change Chart Type > Combo lists it. New in 1.52.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartSeriesFacts {
    pub name: String,
    /// How it is drawn, where a combination chart can have that.
    pub look: Option<crate::SeriesLook>,
    /// How many trendlines it has, or none where it cannot have any. New in 1.58.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trendlines: Option<u32>,
    /// Its place among the series as they are drawn, plot after plot (`data-series` in the picture). New in 1.98.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn: Option<u32>,
    /// `=SERIES(…)` as the formula bar shows it. New in 1.98.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub formula: String,
    /// The cells of its name, of its categories and of its values, each where these are one range. New in 1.98.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_cells: Option<Area>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_cells: Option<Area>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_cells: Option<Area>,
    /// Its name, categories and values as [`Self::formula`] has them. New in 1.99.
    #[serde(default)]
    pub texts: ChartSeriesTexts,
    /// A chart filter leaves it out. New in 1.99.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// How it is drawn. New in 1.100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<Box<ChartSeriesFormat>>,
    /// What its labels say, where it shows any. New in 1.100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labels: Option<Box<ChartLabelsFormat>>,
    /// Its trendlines, as [`Self::trendlines`] counts them. New in 1.104.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trendline_formats: Vec<ChartTrendlineFormat>,
    /// Its error bars along the values, and the horizontal ones that points can have too. New in 1.104.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_bars: Option<Box<ChartErrorBarsFormat>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub horizontal_error_bars: Option<Box<ChartErrorBarsFormat>>,
}

/// The settings of a trendline. New in 1.104.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartTrendlineFormat {
    pub kind: crate::TrendlineKind,
    /// As in [`crate::Trendline`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forward: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backward: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intercept: Option<String>,
    /// Its equation and its R² stand beside it.
    pub equation: bool,
    pub r_squared: bool,
    /// A name of its own in the legend, or none for the one that says its kind and series.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// The settings of the error bars of a series. New in 1.104.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartErrorBarsFormat {
    pub sides: ErrorBarSides,
    /// They end in a short line across.
    pub caps: bool,
    pub amount: ErrorBarAmount,
}

/// New in 1.104.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorBarSides {
    Both,
    Plus,
    Minus,
}

/// How long error bars are. New in 1.104.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorBarAmount {
    /// A number as text, the same for each value.
    Fixed(String),
    /// Percent of each value.
    Percentage(String),
    /// This many standard deviations.
    StandardDeviation(String),
    StandardError,
    /// One amount for each value: a reference, or `{1,2}`. Empty for a side without bars.
    Custom { plus: String, minus: String },
}

/// How a series is drawn. What is not there doesn't count for its kind of chart. New in 1.100.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartSeriesFormat {
    /// Between the groups of columns or bars, in percent of the width of one. All series of its kind and axis share it.
    pub gap: Option<u32>,
    /// How far the columns of a group lie over each other, from -100 to 100 percent. Shared likewise.
    pub overlap: Option<i32>,
    /// The hole of a doughnut, in percent.
    pub hole: Option<u32>,
    /// Where the first slice of a pie or doughnut begins, in degrees.
    pub first_slice: Option<u32>,
    /// How far the slices stand from the middle, in percent.
    pub apart: Option<u32>,
    /// Its line is smoothed.
    pub smooth: Option<bool>,
    pub marker: Option<ChartMarkerFormat>,
}

/// The markers of a series. New in 1.100.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartMarkerFormat {
    /// `automatic`, `none`, `circle`, `dash`, `diamond`, `dot`, `plus`, `square`, `star`, `triangle` or `x`.
    pub shape: String,
    /// In points, or none where the file leaves it to the program.
    pub size: Option<u32>,
}

/// What the labels of a series say. New in 1.100.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartLabelsFormat {
    pub value: bool,
    pub category: bool,
    pub series: bool,
    /// The share of the whole, in a pie or doughnut.
    pub percent: bool,
    /// Between these, or none for a comma.
    pub separator: Option<String>,
    pub place: crate::LabelPlace,
    /// The number format of the labels, or none for that of the cells.
    pub number_format: Option<String>,
}

/// What a series is made of, as a `SERIES` formula writes it: a reference, `"text"` for a name, or `{1,2}`. New in 1.99.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartSeriesTexts {
    pub name: String,
    pub categories: String,
    pub values: String,
    /// The sizes of a bubble series. New in 1.101.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sizes: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartAxisFacts {
    pub shown: bool,
    pub title: Option<String>,
    pub major_gridlines: bool,
    pub minor_gridlines: bool,
}

/// The same resolved chart series used by the host renderer, in plot order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartData {
    pub plots: Vec<ChartPlotData>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartPlotData {
    pub kind: ChartPlotKind,
    pub series: Vec<ChartSeriesData>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChartPlotKind {
    Column,
    Bar,
    Line,
    Area,
    Pie,
    Doughnut,
    Scatter,
    Radar,
    Bubble,
    Stock,
    Waterfall,
    Funnel,
    BoxWhisker,
    Histogram,
    Surface,
    Treemap,
    Sunburst,
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartSeriesData {
    pub name: String,
    pub categories: Vec<Option<RawValue>>,
    pub outer_levels: Vec<Vec<Option<String>>>,
    /// Binary64 values and bubble sizes, with gaps preserved.
    pub values: Vec<Option<u64>>,
    pub sizes: Vec<Option<u64>>,
    pub uses_saved_values: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrawingKind {
    Shape,
    TextBox,
    Picture,
    Connector,
    Group,
    /// Buttons that filter a table ([`DrawingObject::slicer`]). New in 1.81.
    Slicer,
}

/// A slicer of a table with its buttons. A click sets the column's filter with `ModelChange::SetColumnFilter` at `header`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SlicerObject {
    /// None where the slicer has no header.
    pub caption: Option<String>,
    /// How many columns its buttons stand in.
    pub columns: u32,
    /// The height of a button in EMU.
    pub row_height: u32,
    /// It can't be moved or sized by hand.
    pub locked: bool,
    /// The header cell of its column. None for a slicer of PivotTables, and where `reason` says why it shows no buttons.
    pub header: Option<crate::grid::Key>,
    pub items: Vec<SlicerItem>,
    /// The column has a filter.
    pub filtered: bool,
    pub reason: Option<String>,
    pub look: SlicerLook,
    /// The PivotTables that share the data of a slicer of PivotTables. New in 1.90.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pivots: Vec<SlicerPivot>,
}

/// A PivotTable that a slicer filters or can filter. New in 1.90.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlicerPivot {
    /// The first cell of the PivotTable.
    pub at: crate::grid::Key,
    pub name: String,
    pub connected: bool,
}

/// One button of a slicer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlicerItem {
    /// The value as `SetColumnFilter` takes it; none for the blank cells.
    pub value: Option<String>,
    /// What the button says; empty for the blank cells.
    pub label: String,
    pub chosen: bool,
    /// The filters of the other columns leave rows with it.
    pub has_data: bool,
    /// Its number for `ModelChange::ChooseSlicerItems`, in a slicer of PivotTables. New in 1.90.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<u32>,
}

/// The colors of a slicer, as `RRGGBB`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlicerLook {
    pub border: String,
    pub header_line: String,
    pub header_text: String,
    /// Chosen buttons with rows and without, then the others with rows and without.
    pub items: [SlicerItemLook; 4],
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlicerItemLook {
    pub fill: String,
    /// The color at the bottom of a button that goes from one to the other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_to: Option<String>,
    pub border: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawingObject {
    pub id: u32,
    pub name: String,
    /// Its alternative text. New in 1.58.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub kind: DrawingKind,
    pub frame: Option<ObjectFrame>,
    pub hidden: bool,
    /// The retained drawing rotation in 60,000ths of a degree.
    #[serde(default)]
    pub rotation: i64,
    #[serde(default)]
    pub flip_horizontal: bool,
    #[serde(default)]
    pub flip_vertical: bool,
    pub geometry: Option<String>,
    pub text: Option<Vec<String>>,
    pub picture: Option<PictureObject>,
    pub children: Vec<DrawingObject>,
    /// How the object is drawn, on a top-level object that is not a picture. `None` where its geometry is not
    /// one the host can draw.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<Box<crate::DrawnShape>>,
    /// The place of a top-level object among the sheet's charts and drawings, from the bottom to the top.
    #[serde(default)]
    pub layer: u32,
    /// A click runs its assigned macro. New in 1.63. An ActiveX control has it too while the file's macros are off: the
    /// click then gets [`crate::MACRO_IS_OFF`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_macro: bool,
    /// Where a click leads, when it runs no macro. New in 1.85.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<Box<crate::CellHyperlink>>,
    /// An ActiveX control that works: the file's macros are on. New in 1.61.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<Box<LiveControl>>,
    /// What a slicer shows. New in 1.81.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slicer: Option<Box<SlicerObject>>,
}

/// An ActiveX control on a sheet as it is now. It takes input by [`crate::Operation::ControlInput`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveControl {
    /// Its picture, which fills the object's frame, as a `data:` address.
    pub picture: String,
    /// Its size in points as its own code has it, in thousandths.
    pub size: [i64; 2],
    /// The list that it holds open.
    pub list: Option<OpenList>,
    /// Whether it takes the keys.
    pub focused: bool,
    /// The mouse pointer over it, as VBA's MousePointer numbers it.
    pub pointer: i32,
    /// The CSS cursor of its own picture where `pointer` is 99 and it has one. New in 1.116.
    #[serde(default)]
    pub pointer_picture: Option<String>,
    /// After how many ms the arrow that the mouse holds goes a step further: the skin then sends
    /// [`ControlMouse::Repeat`].
    pub repeat: Option<u32>,
    /// The text that a Ctrl+C or Ctrl+X in it took last, for the clipboard, and how many it took so far.
    pub copied: Option<(u64, String)>,
}

/// A list over the sheet, with its place from the control's corner in thousandths of a point.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenList {
    pub picture: String,
    pub left: i64,
    pub top: i64,
    pub width: i64,
    pub height: i64,
}

/// What a person does with a Forms control, or with a drawing that has a macro.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObjectUse {
    /// A click. It turns a check box or an option button over and runs the object's macro.
    Press,
    /// This item of a list or a combo box, from 1.
    Choose(u32),
    /// An arrow of a spinner or a scroll bar: up by its step where this is positive, else down.
    Step(i8),
    /// The bar beside a scroll bar's thumb.
    Page(i8),
    /// The thumb, put at this value.
    Value(i64),
}

/// What a person does with an ActiveX control on a sheet. `shift` adds 1 for Shift, 2 for Ctrl and 4 for Alt.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ControlInput {
    /// `x` and `y` are in points from the control's corner. `button`: 1 left, 2 right, 4 middle.
    Mouse { action: ControlMouse, x: f64, y: f64, button: u8, shift: u8 },
    /// `code` is a VBA KeyCode.
    Key { down: bool, code: u16, shift: u8 },
    /// Typed text.
    Text(String),
    /// What the clipboard holds, just before the Ctrl+V.
    Clipboard(String),
    /// The keys go to the sheet again.
    Leave,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ControlMouse {
    Down,
    DoubleClick,
    Move,
    /// The button is still held on an arrow.
    Repeat,
    Up,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PictureObject {
    pub description: Option<String>,
    pub crop: [i64; 4],
    pub content_type: Option<String>,
    pub stored_bytes: Option<u64>,
    /// Embedded raster image when the retained media is displayable in a browser.
    pub data_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SparklineObject {
    pub at: Key,
    pub kind: String,
    pub marker_points: bool,
    pub color: Option<ObjectColor>,
    pub values: Vec<Option<u64>>,
    pub dates: Vec<Option<u64>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObjectColor {
    Rgb(String),
    Indexed(u32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FormControlObject {
    pub id: u32,
    pub name: String,
    pub kind: String,
    pub frame: Option<ObjectFrame>,
    pub caption: Option<String>,
    pub linked_cell: Option<Key>,
    pub linked_value: Option<RawValue>,
    /// Current face, including a radio group's shared link and stored fallbacks.
    #[serde(default)]
    pub checked: String,
    #[serde(default)]
    pub selected: Option<usize>,
    #[serde(default)]
    pub value: i64,
    #[serde(default)]
    pub horizontal: bool,
    pub items: Vec<String>,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub increment: Option<i64>,
    pub has_macro: bool,
    /// How a button's caption is written, where the workbook states it.
    /// ADDED in contract minor 85.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_look: Option<CaptionLook>,
    /// The items chosen in a list that allows several, from 1; `selected` says nothing there.
    /// ADDED in contract minor 85.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chosen: Option<Vec<u32>>,
    /// It can't be used, and is drawn grey.
    /// ADDED in contract minor 85.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
}

/// The font and place of a button's caption.
/// ADDED in contract minor 85.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CaptionLook {
    /// The font; `None` is the system's.
    pub font: Option<CaptionFont>,
    /// `left`, `center`, `right`, `justify` or `distributed`.
    pub across: Option<String>,
    /// `top`, `center`, `bottom`, `justify` or `distributed`.
    pub down: Option<String>,
}

/// The font of a button's caption.
/// ADDED in contract minor 85.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CaptionFont {
    pub face: String,
    /// In points.
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    /// `#RRGGBB`.
    pub color: String,
}

/// One object in worksheet pixels, before clipping to a pane or print region.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObjectRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl ObjectRect {
    fn centered(self, width: f64, height: f64) -> Self {
        Self {
            x: self.x + (self.width - width) * 0.5,
            y: self.y + (self.height - height) * 0.5,
            width,
            height,
        }
    }

    pub fn unturned(self, degrees: f64) -> Self {
        if (45.0..135.0).contains(&degrees.rem_euclid(180.0)) {
            self.centered(self.height, self.width)
        } else {
            self
        }
    }

    pub fn turned_extent(self, degrees: f64) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        self.centered(
            self.width * cos.abs() + self.height * sin.abs(),
            self.width * sin.abs() + self.height * cos.abs(),
        )
    }
}

impl ObjectRect {
    pub fn intersects(self, layout: &crate::metrics::GridMetrics, region: &crate::print::PrintRegion) -> bool {
        let left = self.x - layout.col_start(region.area.0.3);
        let top = self.y - layout.row_start(region.area.0.2);
        self.width > 0. && self.height > 0. && left < region.width && top < region.height
            && left + self.width > 0. && top + self.height > 0.
    }
}

impl ObjectFrame {
    pub fn rect(self, layout: &crate::metrics::GridMetrics, column_scale: f64) -> ObjectRect {
        let corner = |corner: ObjectCorner| {
            (
                layout.col_start(corner.cell.3) * column_scale + corner.dx * layout.scale,
                layout.row_start(corner.cell.2) + corner.dy * layout.scale,
            )
        };
        let (x, y, width, height) = match self {
            ObjectFrame::Cells { from, to } => {
                let (x, y) = corner(from);
                let (right, bottom) = corner(to);
                (x, y, right - x, bottom - y)
            }
            ObjectFrame::Sized { from, width, height } => {
                let (x, y) = corner(from);
                (x, y, width * layout.scale, height * layout.scale)
            }
            ObjectFrame::Absolute { x, y, width, height } => {
                let scale = layout.scale;
                (x * scale, y * scale, width * scale, height * scale)
            }
        };
        ObjectRect { x, y, width, height }
    }
}
