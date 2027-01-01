//! The changes the page makes to a selected chart (the Chart Design tab) and to selected drawing objects: deleting
//! them, moving them and changing their size. The chart changes go through the preparations the object model uses.

use calc_doc_model::{Chart, ChartErrorBars, ChartLabels, ChartPaint, ChartPlot, ChartTextStyle, ChartTrendline};
use calc_value::{GridArea, SheetId};

use crate::chart::SourceShape;
use crate::chart_source::source_layout;
use crate::{CellEdit, HostSession, HostState, Points, ShapeChange, chart, shapes};

/// One change of the Chart Design tab.
#[derive(Clone, Debug, PartialEq)]
pub enum ChartDesign {
    /// Change Chart Type: a kind by the name Insert > Charts gives it (`column`, `bar-stacked`, `combo`).
    Kind(String),
    /// Switch Row/Column.
    SwitchRowColumn,
    /// Select Data: the cells the chart is drawn from.
    Source(GridArea),
    /// The chart's title, or none.
    Title(Option<String>),
    /// The title of the vertical or the horizontal primary axis, or none.
    AxisTitle {
        /// The axis that stands upright.
        vertical: bool,
        /// Its title.
        title: Option<String>,
    },
    /// The chart's title and those of its primary axes, all at once.
    Titles {
        /// The chart's title.
        title: Option<String>,
        /// The title of the axis that lies flat.
        horizontal: Option<String>,
        /// The title of the axis that stands upright.
        vertical: Option<String>,
    },
    /// Shows or hides a primary axis.
    Axis {
        /// The axis that stands upright.
        vertical: bool,
        /// Whether it is drawn.
        shown: bool,
    },
    /// The table of the values under the plot: none, or one with or without legend keys.
    DataTable(Option<bool>),
    /// Shows or hides the gridlines that start at a primary axis.
    Gridlines {
        /// The axis that stands upright, whose gridlines are horizontal.
        vertical: bool,
        /// The minor gridlines and not the major ones.
        minor: bool,
        /// Whether they are drawn.
        shown: bool,
    },
    /// The legend's place (`r`, `t`, `l`, `b`, `tr`), or no legend.
    Legend(Option<String>),
    /// The values beside the points: none, or shown at a place of [`label_places`] or at the chart's own.
    Labels(Option<Option<String>>),
    /// Change Chart Type > Combo: the plot of each series, in the order of the series.
    Series(Vec<SeriesPlot>),
    /// The lines between the points of a line or area chart and its axis, or between its highest and lowest points.
    Lines {
        /// From each point down to the category axis.
        drop: bool,
        /// From the highest to the lowest point of each category.
        high_low: bool,
    },
    /// Bars between the first and the last series of a line chart.
    UpDownBars(bool),
    /// Whether the series of line charts mark their points.
    Markers(bool),
    /// The error bars of every series: none, or `stdErr`, `percentage` or `stdDev` with its amount.
    ErrorBars(Option<(&'static str, Option<String>)>),
    /// A further trendline of the series at this place in the order of the series.
    Trendline {
        /// The place of the series.
        series: usize,
        /// Its kind and what that needs. The color is the series'.
        line: ChartTrendline,
    },
    /// No trendlines at all.
    NoTrendlines,
    /// Format Trendline: one of the lines of the series at this place, by its number. Its look stays.
    TrendlineSettings { series: usize, place: usize, line: ChartTrendline },
    /// Format Error Bars, of the series at this place: those along the values, or the horizontal ones of points. Their
    /// look stays. Custom amounts come as they are written, plus and minus.
    ErrorBarSettings { series: usize, horizontal: bool, bars: ChartErrorBars, amounts: Option<[String; 2]> },
    /// One part goes.
    Remove(ChartPiece),
    /// The text of the chart's title or of an axis' title.
    Text(ChartPiece, String),
    /// What the formula bar takes: the `SERIES` formula of a series, or the cell that a title shows.
    Formula(ChartPiece, String),
    /// Select Data: the chart's series, all of them, in their order.
    Data(Vec<SeriesEntry>),
    /// Chart Styles: the number that `Chart.ChartStyle` has.
    Style(u16),
    /// How far the label of a point goes from where it is, right and down in millionths of the chart's width and height.
    MoveLabel { series: usize, point: u32, by: [i32; 2] },
    /// Where a title, the legend or the plot area stands: left, top, width and height in millionths of the chart's.
    Place(ChartPiece, [u32; 4]),
    /// Format Data Series, of the series at this place.
    SeriesSettings(usize, Box<SeriesSettings>),
    /// Format Data Labels, of the series at this place or of all that show labels: what they say, between what, where,
    /// and their number format.
    LabelSettings(Option<usize>, Box<ChartLabels>),
    /// Format Axis.
    AxisSettings(Box<AxisSettings>),
    /// All its primary axes at once.
    Axes(bool),
    /// Takes every gridline away.
    NoGridlines,
    /// Quick Layout, by its number.
    Layout(u8),
    /// Change Colors: the number that `Chart.ChartColor` has.
    Colors(u8),
    /// Shape Fill and Shape Outline: how a part is drawn, or the chart as a whole.
    Look(Option<ChartPiece>, PartLook),
    /// Format Chart Element: the looks one after another, and where the legend stands and whether it lies over the plot.
    PartFormat { piece: Option<ChartPiece>, looks: Vec<PartLook>, legend: Option<(String, bool)> },
    /// Reset to Match Style: the part looks as the chart's style says again, or the whole chart does.
    MatchStyle(Option<ChartPiece>),
}

/// A part of a chart that can be chosen. An axis has its number in the file, a series its place in the order of the
/// series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum ChartPiece {
    Title,
    Legend,
    LegendEntry(u32),
    PlotArea,
    DataTable,
    Axis(u32),
    AxisTitle(u32),
    Gridlines { axis: u32, minor: bool },
    Series(usize),
    /// A point of a series.
    Point { series: usize, point: u32 },
    Labels(usize),
    /// The label of one point.
    Label { series: usize, point: u32 },
    ErrorBars(usize),
    Trendline { series: usize, line: usize },
    DropLines,
    HighLowLines,
    UpDownBars,
}

/// How a series is drawn. What is not there stays as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeriesSettings {
    /// In percent of a column, for all columns of its plot.
    pub gap: Option<u32>,
    pub overlap: Option<i32>,
    /// In percent, for the whole doughnut.
    pub hole: Option<u32>,
    /// In degrees.
    pub first_slice: Option<u32>,
    /// How far the slices stand from the middle, in percent.
    pub apart: Option<u32>,
    pub smooth: Option<bool>,
    /// The name of the markers' shape, or none for the automatic one, and their size in points.
    pub marker: Option<(Option<String>, Option<u32>)>,
}

fn set_series(held: &Chart, place: usize, wanted: &SeriesSettings) -> Result<Chart, String> {
    let (at, own) = series_at(held, place).ok_or("The series no longer exists.")?;
    let mut changed = held.clone();
    let plot = &mut changed.plots[at];
    let within = |value: Option<u32>, most: u32, what: &str| match value {
        Some(value) if value > most => Err(format!("{what} is at most {most}.")),
        _ => Ok(()),
    };
    within(wanted.gap, 500, "The gap")?;
    within(wanted.first_slice, 360, "The angle of the first slice")?;
    within(wanted.apart, 400, "The distance of the slices")?;
    if wanted.overlap.is_some_and(|overlap| !(-100..=100).contains(&overlap)) {
        return Err("The overlap is between -100 and 100.".into());
    }
    if wanted.hole.is_some_and(|hole| !(10..=90).contains(&hole)) {
        return Err("The hole is between 10 and 90 percent.".into());
    }
    let (bars, slices) = (plot.kind == "barChart", matches!(plot.kind.as_str(), "pieChart" | "doughnutChart"));
    let lines = matches!(plot.kind.as_str(), "lineChart" | "scatterChart");
    if bars {
        plot.bar_gap = wanted.gap.unwrap_or(plot.bar_gap);
        plot.bar_overlap = wanted.overlap.unwrap_or(plot.bar_overlap);
    }
    if plot.kind == "doughnutChart" && let Some(hole) = wanted.hole {
        plot.hole = hole as u8;
    }
    if slices && let Some(angle) = wanted.first_slice {
        plot.first_slice = angle as u16 % 360;
    }
    let marked = plot.markers || plot.kind == "scatterChart";
    let series = &mut plot.series[own];
    let whole = series.exploded.iter().find(|(point, _)| point.is_none()).map_or(0, |(_, percent)| *percent);
    if slices && let Some(apart) = wanted.apart.filter(|apart| *apart != whole) {
        // One said for the whole series is said for each of its slices.
        series.exploded.clear();
        if apart > 0 {
            series.exploded.push((None, apart));
        }
    }
    if lines && let Some(smooth) = wanted.smooth {
        series.smooth = smooth;
    }
    if lines && let Some((shape, size)) = &wanted.marker {
        if shape.as_deref().is_some_and(|shape| !["none", "circle", "dash", "diamond", "dot", "plus", "square", "star", "triangle", "x"].contains(&shape)) {
            return Err("The markers have no such shape.".into());
        }
        if size.is_some_and(|size| !(2..=72).contains(&size)) {
            return Err("The size of the markers is between 2 and 72 points.".into());
        }
        let now = match &series.marker {
            Some(marker) => (marker.symbol.clone().filter(|symbol| symbol != "auto"), marker.size),
            None => ((!marked).then(|| "none".into()), None),
        };
        if now != (shape.clone(), *size) {
            let marker = series.marker.get_or_insert_with(Default::default);
            (marker.symbol, marker.size) = (shape.clone(), *size);
        }
    }
    Ok(changed)
}

/// The label of one point, which has settings of its own from now on: those of the series' labels at first.
fn own_label(chart: &mut Chart, place: usize, point: u32) -> Result<&mut ChartLabels, String> {
    let (at, own) = series_at(chart, place).ok_or("The series no longer exists.")?;
    let plot = &mut chart.plots[at];
    let inherited = plot.labels.clone();
    let series = &mut plot.series[own];
    let labels = series.labels.get_or_insert_with(|| inherited.unwrap_or_default());
    if labels.deleted {
        return Err("The point has no label.".into());
    }
    if !labels.points.iter().any(|(at, _)| *at == point) {
        let whole = ChartLabels { points: Vec::new(), ..labels.clone() };
        labels.points.push((point, whole));
        labels.points.sort_by_key(|(at, _)| *at);
    }
    labels.points.iter_mut().find(|(at, _)| *at == point).map(|(_, own)| own).filter(|own| !own.deleted).ok_or_else(|| "The point has no label.".into())
}

/// Whether a series shows labels that say something.
fn labeled(plot: &calc_doc_model::ChartPlot, series: &calc_doc_model::ChartSeries) -> bool {
    series.labels.as_ref().or(plot.labels.as_ref())
        .is_some_and(|labels| !labels.deleted && (labels.value || labels.category || labels.series || labels.percent))
}

fn set_labels(held: &Chart, place: Option<usize>, wanted: &ChartLabels) -> Result<Chart, String> {
    if !(wanted.value || wanted.category || wanted.series || wanted.percent) {
        return Err("Choose what the labels say.".into());
    }
    let one = match place {
        Some(place) => Some(series_at(held, place).ok_or("The series no longer exists.")?),
        None => None,
    };
    let mut changed = held.clone();
    for (at, plot) in changed.plots.iter_mut().enumerate() {
        let places = label_places(&plot.kind, plot.grouping.as_deref());
        let slices = matches!(plot.kind.as_str(), "pieChart" | "doughnutChart");
        for own in 0..plot.series.len() {
            if one.is_some_and(|one| one != (at, own)) || !labeled(plot, &plot.series[own]) {
                continue;
            }
            let mut labels = plot.series[own].labels.clone().or_else(|| plot.labels.clone()).unwrap_or_default();
            (labels.value, labels.category, labels.series, labels.percent) = (wanted.value, wanted.category, wanted.series, wanted.percent && slices);
            labels.separator.clone_from(&wanted.separator);
            if !places.is_empty() {
                labels.position = wanted.position.clone().filter(|at| places.contains(&at.as_str()));
            }
            labels.number_format.clone_from(&wanted.number_format);
            let series = &mut plot.series[own];
            (series.show_values, series.value_labels_source_linked) = (Some(false), false);
            series.labels = Some(labels);
        }
    }
    Ok(changed)
}

/// How an axis counts and what stands beside it. What is not there is automatic.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AxisSettings {
    pub axis: u32,
    /// The smallest and the largest value, and the steps of the larger and the smaller marks: for an axis of values.
    pub numbers: [Option<String>; 4],
    pub log_base: Option<String>,
    pub reversed: bool,
    /// A name of `c:builtInUnit`, or a number.
    pub unit: Option<String>,
    /// `c:majorTickMark` and `c:minorTickMark`.
    pub marks: [Option<String>; 2],
    /// It has no labels.
    pub hidden: bool,
    /// Its labels stand at the `low` or the `high` end of the other axis.
    pub labels_at: Option<String>,
    pub number_format: Option<String>,
    /// One label for so many names: for an axis of names.
    pub label_every: Option<u32>,
}

fn set_axis(host: &HostState, sheet: SheetId, held: &Chart, wanted: &AxisSettings) -> Result<Chart, String> {
    let mut changed = held.clone();
    let axis = changed.axes.iter_mut().find(|axis| axis.id == wanted.axis).ok_or("The axis no longer exists.")?;
    let number = |text: &Option<String>| text.as_deref().map(|text| {
        text.trim().parse::<f64>().ok().filter(|value| value.is_finite()).ok_or("The bounds and the units of an axis are numbers.")
    }).transpose();
    if axis.kind == "valAx" {
        let [minimum, maximum, major, minor] = [number(&wanted.numbers[0])?, number(&wanted.numbers[1])?, number(&wanted.numbers[2])?, number(&wanted.numbers[3])?];
        let base = number(&wanted.log_base)?;
        if minimum.zip(maximum).is_some_and(|(minimum, maximum)| minimum >= maximum) {
            return Err("The minimum must be less than the maximum.".into());
        }
        if [major, minor].into_iter().flatten().any(|unit| unit <= 0.) {
            return Err("The units must be more than zero.".into());
        }
        if major.zip(minor).is_some_and(|(major, minor)| minor > major) {
            return Err("The minor unit must not be more than the major unit.".into());
        }
        if base.is_some_and(|base| !(2.0..=1000.0).contains(&base)) {
            return Err("The base of a logarithmic scale is a number between 2 and 1000.".into());
        }
        if base.is_some() && [minimum, maximum].into_iter().flatten().any(|bound| bound <= 0.) {
            return Err("The bounds of a logarithmic scale must be more than zero.".into());
        }
        let text = |value: Option<f64>| value.map(|value| value.to_string());
        (axis.minimum, axis.maximum, axis.major_unit, axis.minor_unit) = (text(minimum), text(maximum), text(major), text(minor));
        axis.log_base = text(base);
        // An axis that begins to count in a unit says so.
        axis.display_unit_label = wanted.unit.is_some() && (axis.display_unit.is_none() || axis.display_unit_label);
        axis.display_unit.clone_from(&wanted.unit);
    } else if axis.kind == "catAx" {
        axis.label_skip = wanted.label_every.filter(|every| *every > 0);
    }
    axis.reversed = wanted.reversed;
    let [major, minor] = wanted.marks.clone();
    // A mark that no one stated stays so where none is wanted.
    for (own, wanted) in [(&mut axis.major_tick, major), (&mut axis.minor_tick, minor)] {
        if own.as_deref().unwrap_or("none") != wanted.as_deref().unwrap_or("none") {
            *own = wanted;
        }
    }
    (axis.tick_labels_hidden, axis.labels_at) = (wanted.hidden, wanted.labels_at.clone());
    axis.number_format.clone_from(&wanted.number_format);
    let axis = axis.clone();
    if axis.kind == "valAx" && !axes_of_2016(held) {
        chart::validate_axis_view(host, sheet, &held.part, &axis)?;
    }
    Ok(changed)
}

/// Where the series at `place` in the order of the series is held: its plot, and its place there.
pub fn series_at(chart: &Chart, place: usize) -> Option<(usize, usize)> {
    let mut order: Vec<_> = chart.plots.iter().enumerate()
        .flat_map(|(at, plot)| plot.series.iter().enumerate().map(move |(own, series)| (series.order.unwrap_or(series.index), at, own))).collect();
    order.sort_unstable();
    order.get(place).map(|(_, at, own)| (*at, *own))
}

/// Takes one series out of the chart, with its plot and the axes that only this plot had.
pub(crate) fn remove_series(chart: &mut Chart, at: usize, own: usize) {
    let was_primary = !on_secondary(chart, &chart.plots[at]);
    chart.plots[at].series.remove(own);
    if chart.plots[at].series.is_empty() && chart.plots.len() > 1 {
        let gone = chart.plots.remove(at);
        // Those that stay move to the primary axes when nothing is left there.
        if !chart.plots.iter().any(|plot| plot.axis_ids == gone.axis_ids) && was_primary {
            let old = chart.plots[0].axis_ids.clone();
            chart.plots.iter_mut().filter(|plot| plot.axis_ids == old).for_each(|plot| plot.axis_ids.clone_from(&gone.axis_ids));
        }
        let used: Vec<u32> = chart.plots.iter().flat_map(|plot| plot.axis_ids.clone()).collect();
        chart.axes.retain(|axis| used.contains(&axis.id));
    }
}

/// One thing about how a part of a chart is drawn. A color is `RRGGBB` or one of the theme with its changes, as
/// [`calc_doc_model::ChartPaint`] holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PartLook {
    /// The color inside, or none.
    Fill(Option<String>),
    /// The color of the line or outline, or none.
    Line(Option<String>),
    /// How wide that is, in EMU.
    Width(u32),
    /// How it is broken into dashes: a preset of DrawingML.
    Dash(String),
    /// Colors inside that run into each other.
    Blend(calc_doc_model::ChartGradient),
    /// How its text looks.
    Font(FontChange),
    /// The shadow under it, or none.
    Shadow(Option<calc_doc_model::ShapeShadow>),
    /// This is as the chart's style has it again.
    Automatic(Automatic),
}

/// What of a part [`PartLook::Automatic`] gives back to the chart's style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Automatic {
    Fill,
    Line,
    Width,
}

/// How a part is drawn now ([`chart_looks`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownLook {
    /// Its inside, or none for a part that is only a line.
    pub fill: Option<ShownColor>,
    pub line: ShownColor,
    /// How wide its line is, in EMU, where the chart says so.
    pub width: Option<u32>,
    /// A preset of DrawingML, where the chart says so.
    pub dash: Option<String>,
}

/// A color as [`ShownLook`] has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShownColor {
    /// What the chart's style gives the part.
    Automatic,
    None,
    /// `RRGGBB`.
    Solid(String),
    /// Colors that run into each other, a pattern, or a color of the theme that is not there.
    Other,
}

/// What changes about the letters of a chart's text. What is not there stays.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FontChange {
    /// The name of the typeface.
    pub family: Option<String>,
    /// The size in hundredths of a point.
    pub size: Option<u32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    /// The color, or the one it has without a setting.
    pub color: Option<Option<String>>,
}

impl FontChange {
    pub(crate) fn put(&self, style: &mut ChartTextStyle) {
        if self.size.is_some() { style.size = self.size }
        if self.bold.is_some() { style.bold = self.bold }
        if self.italic.is_some() { style.italic = self.italic }
        if self.family.is_some() { style.family.clone_from(&self.family) }
        if let Some(color) = &self.color { style.color.clone_from(color) }
    }

    /// The font of the chart itself is that of every text in it.
    pub(crate) fn put_all(&self, chart: &mut Chart) {
        self.put(&mut chart.text_style);
        let mut texts: Vec<String> = chart.element_text.keys().cloned().collect();
        if shows_title(chart) {
            texts.push("title".into());
        }
        for text in texts {
            self.put(chart.element_text.entry(text).or_default());
        }
        // A title is a fifth larger, also when it had a size of its own (Excel 16.0.20729).
        if chart.text_style.size.is_some() && let Some(title) = chart.element_text.get_mut("title") {
            title.size = None;
        }
    }

    /// The font of a series' labels. The labels that differ take it as well.
    pub(crate) fn put_labels(&self, labels: &mut ChartLabels) {
        self.put(&mut labels.text);
        labels.points.iter_mut().for_each(|(_, own)| self.put(&mut own.text));
    }
}

/// Whether the chart shows a title.
pub(crate) fn shows_title(chart: &Chart) -> bool {
    chart.title.is_some() || chart.title_formula.is_some() || chart.automatic_title()
        || !chart.auto_title_deleted && chart.plots.iter().map(|plot| plot.series.len()).sum::<usize>() == 1
}

/// How a text of a chart shows, with what it takes from the chart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownFont {
    /// In hundredths of a point.
    pub size: u32,
    pub bold: bool,
    /// The text or the chart says whether it is bold, which else follows from what it is.
    pub states_bold: bool,
    pub italic: bool,
    pub family: String,
    /// The color, where something states one.
    pub color: Option<String>,
}

/// `own` is what the text says itself. `title` is the chart's title, bold by itself where that is so, and `axis` the
/// title of an axis.
pub(crate) fn shown_font(host: &HostState, all: &ChartTextStyle, own: &ChartTextStyle, title: Option<bool>, axis: bool) -> ShownFont {
    let plain = if title.is_some() { all.size.map_or(1800, |size| size.saturating_mul(6) / 5) } else { all.size.unwrap_or(1000) };
    ShownFont {
        size: own.size.unwrap_or(plain),
        bold: own.bold.or(all.bold).unwrap_or_else(|| title.unwrap_or(axis)),
        states_bold: own.bold.or(all.bold).is_some(),
        italic: own.italic.or(all.italic).unwrap_or(false),
        family: host.theme_typeface(own.family.as_deref().or(all.family.as_deref())),
        color: own.color.as_ref().or(all.color.as_ref()).cloned(),
    }
}

/// The key of a part in [`Chart::element_text`].
fn text_key(piece: ChartPiece) -> Option<String> {
    Some(match piece {
        ChartPiece::Title => "title".into(),
        ChartPiece::Legend | ChartPiece::LegendEntry(_) => "legend".into(),
        ChartPiece::Axis(id) => format!("axis:{id}"),
        ChartPiece::AxisTitle(id) => format!("axis-title:{id}"),
        _ => return None,
    })
}

/// How the text of a part shows in `view`, or none where it has no text. Without a part, the text that says nothing else.
pub fn chart_font(host: &HostState, chart: &Chart, view: &crate::ChartView, piece: Option<ChartPiece>) -> Option<ShownFont> {
    let labels = |place: usize| {
        let (at, own) = series_at(chart, place)?;
        let plot = &chart.plots[at];
        plot.series[own].labels.as_ref().or(plot.labels.as_ref())
    };
    let own = match piece {
        None => ChartTextStyle::default(),
        Some(ChartPiece::DataTable) => chart.data_table.as_ref()?.text.clone(),
        Some(ChartPiece::Labels(place)) => labels(place)?.text.clone(),
        Some(ChartPiece::Label { series, point }) => {
            let labels = labels(series)?;
            labels.points.iter().find(|(at, _)| *at == point).map_or(&labels.text, |(_, own)| &own.text).clone()
        }
        Some(piece) => view.element_text.get(&text_key(piece)?).cloned().unwrap_or_default(),
    };
    let title = (piece == Some(ChartPiece::Title)).then_some(chart.looks.title_bold);
    Some(shown_font(host, &view.text_style, &own, title, matches!(piece, Some(ChartPiece::AxisTitle(_)))))
}

/// Gives the text of `piece` another look; without one all texts of the chart.
fn lettered(chart: &mut Chart, piece: Option<ChartPiece>, change: &FontChange) -> Result<(), String> {
    const GONE: &str = "This part of the chart no longer exists.";
    match piece {
        None => change.put_all(chart),
        Some(ChartPiece::DataTable) => change.put(&mut chart.data_table.as_mut().ok_or(GONE)?.text),
        Some(ChartPiece::Labels(place)) => {
            let (at, own) = series_at(chart, place).ok_or(GONE)?;
            let plot = &mut chart.plots[at];
            let inherited = plot.labels.clone();
            change.put_labels(plot.series[own].labels.get_or_insert_with(|| inherited.unwrap_or_default()));
        }
        Some(ChartPiece::Label { series, point }) => change.put(&mut own_label(chart, series, point)?.text),
        Some(piece) => {
            let key = text_key(piece).ok_or("This part of a chart has no text. Choose its title, its legend, an axis or labels.")?;
            if chart.element_text_complex.contains(&key) {
                return Err("Changing a text whose parts look different is not modelled yet (dc-zjsg.6).".into());
            }
            change.put(chart.element_text.entry(key).or_default());
        }
    }
    Ok(())
}

impl PartLook {
    fn paint(&self, paint: &mut ChartPaint) {
        match self {
            Self::Fill(color) => {
                (paint.fill, paint.no_fill, paint.gradient, paint.alpha) = (color.clone(), color.is_none(), None, None);
            }
            Self::Line(color) => (paint.line, paint.no_line) = (color.clone(), color.is_none()),
            Self::Width(width) => paint.width = Some(*width),
            Self::Dash(dash) => paint.dash = Some(dash.clone()),
            Self::Blend(gradient) => {
                let first = gradient.stops.first().and_then(|(_, color)| color.clone());
                (paint.fill, paint.no_fill, paint.gradient, paint.alpha) = (first, false, Some(gradient.clone()), None);
            }
            // These are changed where they are ([`lettered`], [`automatic`]).
            Self::Font(_) | Self::Automatic(_) => {}
            Self::Shadow(shadow) => paint.shadow.clone_from(shadow),
        }
    }

    /// A part that has its fill and its outline in the older fields too, which count first.
    fn paint_all(&self, fill: &mut Option<String>, paint: &mut ChartPaint, border: &mut calc_doc_model::ChartBorder) {
        self.paint(paint);
        match self {
            Self::Fill(color) => fill.clone_from(color),
            Self::Line(color) => {
                (border.color, border.none) = (color.clone(), color.is_none());
                border.width = border.width.or(paint.width);
                border.dash = border.dash.take().or_else(|| paint.dash.clone());
            }
            Self::Width(width) => border.width = Some(*width),
            Self::Dash(dash) => border.dash = Some(dash.clone()),
            // That field has one color.
            Self::Blend(_) => *fill = None,
            Self::Font(_) | Self::Shadow(_) | Self::Automatic(_) => {}
        }
    }
}

/// How the chart itself and the parts are drawn that have no settings but their fill and their line, and the titles.
pub fn chart_looks(chart: &Chart, view: &crate::ChartView) -> Vec<(Option<ChartPiece>, ShownLook)> {
    let style = crate::chart_styles::matching(chart);
    let nothing = ChartPaint::default();
    let solid = |color: Option<&String>| color.filter(|color| color.len() == 6 && color.bytes().all(|b| b.is_ascii_hexdigit())).cloned().map_or(ShownColor::Other, ShownColor::Solid);
    // `fill` and `line` are the colors that are drawn. A part that is only a line has none inside.
    let look = |own: &ChartPaint, style: &ChartPaint, inside: bool, fill: Option<&String>, line: Option<&String>| ShownLook {
        fill: inside.then(|| {
            if (&own.fill, own.no_fill, &own.gradient) == (&style.fill, style.no_fill, &style.gradient) {
                ShownColor::Automatic
            } else if own.no_fill {
                ShownColor::None
            } else if own.gradient.is_some() {
                ShownColor::Other
            } else {
                solid(fill)
            }
        }),
        line: if (&own.line, own.no_line) == (&style.line, style.no_line) {
            ShownColor::Automatic
        } else if own.no_line {
            ShownColor::None
        } else {
            solid(line)
        },
        width: own.width,
        dash: own.dash.clone(),
    };
    // What this session changed is in the older fields, and counts first.
    let framed = |fill: &Option<String>, paint: &ChartPaint, border: &calc_doc_model::ChartBorder| ChartPaint {
        fill: fill.clone().or_else(|| paint.fill.clone()),
        no_fill: paint.no_fill && fill.is_none(),
        gradient: paint.gradient.clone().filter(|_| fill.is_none()),
        line: border.color.clone().or_else(|| paint.line.clone()),
        no_line: border.none || paint.no_line && *border == Default::default(),
        width: border.width,
        dash: border.dash.clone(),
        ..Default::default()
    };
    let area = |chart: &Chart| framed(&chart.area_fill, &chart.area_paint, &chart.area_border);
    let plot = |chart: &Chart| framed(&chart.plot_fill, &chart.plot_paint, &chart.plot_border);
    let mut looks = vec![
        (None, look(&area(chart), &area(&style), true, view.area_paint.fill.as_ref(), view.area_paint.line.as_ref())),
        (Some(ChartPiece::PlotArea), look(&plot(chart), &plot(&style), true, view.plot_paint.fill.as_ref(), view.plot_paint.line.as_ref())),
    ];
    let mut element = |piece, key: &str| {
        let shown = view.element_paint.get(key);
        let (own, style) = (chart.element_paint.get(key).unwrap_or(&nothing), style.element_paint.get(key).unwrap_or(&nothing));
        looks.push((Some(piece), look(own, style, true, shown.and_then(|shown| shown.fill.as_ref()), shown.and_then(|shown| shown.line.as_ref()))));
    };
    if view.title.is_some() {
        element(ChartPiece::Title, "title");
    }
    if chart.legend.is_some() {
        element(ChartPiece::Legend, "legend");
    }
    for axis in chart.axes.iter().filter(|axis| axis.title.is_some() || axis.title_formula.is_some()) {
        element(ChartPiece::AxisTitle(axis.id), &format!("axis-title:{}", axis.id));
    }
    if let Some(table) = &chart.data_table {
        let shown = view.data_table.as_ref().map(|table| &table.paint);
        let style = style.data_table.as_ref().map_or(&nothing, |table| &table.paint);
        // Its inside is not drawn, so it isn't offered.
        looks.push((Some(ChartPiece::DataTable), look(&table.paint, style, false, None, shown.and_then(|shown| shown.line.as_ref()))));
    }
    for axis in &chart.axes {
        let of = |axes: &[calc_doc_model::ChartAxis], minor: bool| {
            let axis = axes.iter().find(|own| own.id == axis.id)?;
            let mut paint = if minor { axis.minor_gridlines.clone()? } else { axis.major_gridlines.clone()? };
            if let (false, Some(color)) = (minor, &axis.major_gridline_color) {
                paint.line = Some(color.clone());
            }
            Some(paint)
        };
        for minor in [false, true] {
            if let Some(own) = of(&chart.axes, minor) {
                let shown = of(&view.axes, minor).and_then(|shown| shown.line);
                let piece = ChartPiece::Gridlines { axis: axis.id, minor };
                looks.push((Some(piece), look(&own, &of(&style.axes, minor).unwrap_or_default(), false, None, shown.as_ref())));
            }
        }
    }
    for (at, plot) in chart.plots.iter().enumerate() {
        let (Some(plain), Some(shown)) = (style.plots.get(at), view.plots.get(at)) else { continue };
        for (there, piece, own, style, shown) in [
            (plot.drop_lines, ChartPiece::DropLines, &plot.drop_paint, &plain.drop_paint, &shown.drop_paint),
            (plot.high_low_lines, ChartPiece::HighLowLines, &plot.high_low_paint, &plain.high_low_paint, &shown.high_low_paint),
            (plot.up_down_bars, ChartPiece::UpDownBars, &plot.up_paint, &plain.up_paint, &shown.up_paint),
        ] {
            if !there || looks.iter().any(|(held, _)| *held == Some(piece)) {
                continue;
            }
            let bars = piece == ChartPiece::UpDownBars;
            let mut look = look(own, style, bars, shown.fill.as_ref(), shown.line.as_ref());
            // The bars up and down are one part here. A file can give them colors of their own.
            if bars && (&plot.down_paint.fill, plot.down_paint.no_fill, &plot.down_paint.gradient) != (&own.fill, own.no_fill, &own.gradient) {
                look.fill = Some(ShownColor::Other);
            }
            looks.push((Some(piece), look));
        }
    }
    looks
}

/// Gives this of a part back to the chart's style. The rest of its look stays.
fn automatic(chart: &mut Chart, piece: Option<ChartPiece>, what: Automatic) -> Result<(), String> {
    const GONE: &str = "This part of the chart no longer exists.";
    let mut style = chart.clone();
    matched(&mut style, piece)?;
    let give = |now: &mut ChartPaint, style: &ChartPaint| match what {
        Automatic::Fill => (now.fill, now.no_fill, now.gradient, now.alpha) = (style.fill.clone(), style.no_fill, style.gradient.clone(), style.alpha),
        Automatic::Line => (now.line, now.no_line) = (style.line.clone(), style.no_line),
        Automatic::Width => now.width = style.width,
    };
    // A part that has its fill and its outline in the older fields too.
    let give_framed = |now: (&mut Option<String>, &mut ChartPaint, &mut calc_doc_model::ChartBorder), style: (&Option<String>, &ChartPaint, &calc_doc_model::ChartBorder)| {
        give(now.1, style.1);
        match what {
            Automatic::Fill => now.0.clone_from(style.0),
            Automatic::Line => (now.2.color, now.2.none) = (style.2.color.clone(), style.2.none),
            Automatic::Width => now.2.width = style.2.width,
        }
    };
    match piece {
        None => give_framed((&mut chart.area_fill, &mut chart.area_paint, &mut chart.area_border), (&style.area_fill, &style.area_paint, &style.area_border)),
        Some(ChartPiece::PlotArea) => {
            give_framed((&mut chart.plot_fill, &mut chart.plot_paint, &mut chart.plot_border), (&style.plot_fill, &style.plot_paint, &style.plot_border));
        }
        Some(piece @ (ChartPiece::Title | ChartPiece::Legend | ChartPiece::AxisTitle(_))) => {
            let key = match piece {
                ChartPiece::Title => "title".to_owned(),
                ChartPiece::AxisTitle(id) => format!("axis-title:{id}"),
                _ => "legend".to_owned(),
            };
            let mut now = chart.element_paint.remove(&key).unwrap_or_default();
            give(&mut now, &style.element_paint.get(&key).cloned().unwrap_or_default());
            if now != ChartPaint::default() {
                chart.element_paint.insert(key, now);
            }
        }
        Some(ChartPiece::DataTable) => {
            let style = style.data_table.map(|table| table.paint).unwrap_or_default();
            give(&mut chart.data_table.as_mut().ok_or(GONE)?.paint, &style);
        }
        Some(ChartPiece::Gridlines { axis, minor }) => {
            let style = style.axes.iter().find(|own| own.id == axis).ok_or(GONE)?;
            let axis = chart.axes.iter_mut().find(|own| own.id == axis).ok_or(GONE)?;
            let (now, held) = if minor { (&mut axis.minor_gridlines, &style.minor_gridlines) } else { (&mut axis.major_gridlines, &style.major_gridlines) };
            give(now.as_mut().ok_or(GONE)?, held.as_ref().ok_or(GONE)?);
            if !minor && what == Automatic::Line {
                axis.major_gridline_color.clone_from(&style.major_gridline_color);
            }
        }
        Some(piece @ (ChartPiece::DropLines | ChartPiece::HighLowLines | ChartPiece::UpDownBars)) => {
            for (plot, style) in chart.plots.iter_mut().zip(&style.plots) {
                match piece {
                    ChartPiece::DropLines => give(&mut plot.drop_paint, &style.drop_paint),
                    ChartPiece::HighLowLines => give(&mut plot.high_low_paint, &style.high_low_paint),
                    _ => {
                        give(&mut plot.up_paint, &style.up_paint);
                        give(&mut plot.down_paint, &style.down_paint);
                    }
                }
            }
        }
        Some(_) => return Err("Reset this part of the chart to match the style instead.".into()),
    }
    Ok(())
}

/// Draws `piece` in another way; without one the chart as a whole, which is its area.
fn painted(chart: &mut Chart, piece: Option<ChartPiece>, look: &PartLook) -> Result<(), String> {
    const GONE: &str = "This part of the chart no longer exists.";
    const NO_INSIDE: &str = "This part of a chart is only a line and has no fill.";
    if let PartLook::Font(change) = look {
        return lettered(chart, piece, change);
    }
    if let PartLook::Automatic(what) = look {
        return automatic(chart, piece, *what);
    }
    if matches!(look, PartLook::Shadow(_)) && matches!(piece, Some(
        ChartPiece::Axis(_) | ChartPiece::Gridlines { .. } | ChartPiece::ErrorBars(_) | ChartPiece::Trendline { .. }
            | ChartPiece::DropLines | ChartPiece::HighLowLines | ChartPiece::UpDownBars | ChartPiece::DataTable
    )) {
        return Err("A shadow under this part of a chart is not modelled yet (dc-zjsg.6).".into());
    }
    let lined = matches!(look, PartLook::Fill(_) | PartLook::Blend(_));
    let element = |chart: &mut Chart, key: String| look.paint(chart.element_paint.entry(key).or_default());
    let plots = |chart: &mut Chart, of: fn(&mut ChartPlot) -> Vec<&mut ChartPaint>| chart.plots.iter_mut().flat_map(of).for_each(|paint| look.paint(paint));
    match piece {
        None => look.paint_all(&mut chart.area_fill, &mut chart.area_paint, &mut chart.area_border),
        Some(ChartPiece::PlotArea) => look.paint_all(&mut chart.plot_fill, &mut chart.plot_paint, &mut chart.plot_border),
        Some(ChartPiece::Title) => element(chart, "title".into()),
        Some(ChartPiece::Legend) => element(chart, "legend".into()),
        Some(ChartPiece::AxisTitle(id)) => element(chart, format!("axis-title:{id}")),
        Some(ChartPiece::LegendEntry(_)) => return Err("The key of a legend entry looks as its series does.".into()),
        Some(ChartPiece::DataTable) => look.paint(&mut chart.data_table.as_mut().ok_or(GONE)?.paint),
        Some(ChartPiece::Series(place)) => {
            let (at, own) = series_at(chart, place).ok_or(GONE)?;
            let plot = &mut chart.plots[at];
            let marked = matches!(plot.kind.as_str(), "lineChart" | "scatterChart" | "radarChart") && plot.style.as_deref() != Some("filled");
            let series = &mut plot.series[own];
            if marked && lined {
                // The inside of a line are its markers.
                look.paint(&mut series.marker.get_or_insert_default().paint);
            } else {
                let held = series.fill.clone();
                look.paint_all(&mut series.fill, &mut series.paint, &mut series.line);
                // Both the line and its markers throw it.
                if marked && matches!(look, PartLook::Shadow(_)) && let Some(marker) = &mut series.marker {
                    look.paint(&mut marker.paint);
                }
                // A line has its color as the color of the series too.
                if let (true, PartLook::Line(color)) = (marked, look) {
                    series.fill = color.clone().or(held);
                }
            }
            // The points that have this from their own follow.
            for (_, paint) in &mut series.points {
                look.paint(paint);
            }
        }
        Some(ChartPiece::Point { series: place, point }) => {
            let (at, own) = series_at(chart, place).ok_or(GONE)?;
            let points = &mut chart.plots[at].series[own].points;
            let place = points.iter().position(|(own, _)| *own == point).unwrap_or_else(|| {
                points.push((point, ChartPaint::default()));
                points.len() - 1
            });
            look.paint(&mut points[place].1);
            points.sort_by_key(|(own, _)| *own);
        }
        Some(ChartPiece::Labels(place)) => {
            let (at, own) = series_at(chart, place).ok_or(GONE)?;
            let labels = chart.plots[at].series[own].labels.as_mut().ok_or(GONE)?;
            look.paint(&mut labels.paint);
            labels.points.iter_mut().for_each(|(_, own)| look.paint(&mut own.paint));
        }
        Some(ChartPiece::Label { series, point }) => look.paint(&mut own_label(chart, series, point)?.paint),
        Some(_) if lined && piece != Some(ChartPiece::UpDownBars) => return Err(NO_INSIDE.into()),
        Some(ChartPiece::Axis(id)) => {
            let axis = chart.axes.iter_mut().find(|axis| axis.id == id).ok_or(GONE)?;
            look.paint(&mut axis.paint);
            if let PartLook::Line(color) = look {
                (axis.line_color, axis.line_hidden) = (color.clone(), color.is_none());
            }
        }
        Some(ChartPiece::Gridlines { axis, minor }) => {
            let axis = chart.axes.iter_mut().find(|own| own.id == axis).ok_or(GONE)?;
            let lines = if minor { &mut axis.minor_gridlines } else { &mut axis.major_gridlines };
            look.paint(lines.as_mut().ok_or(GONE)?);
            if let (PartLook::Line(color), false) = (look, minor) {
                axis.major_gridline_color.clone_from(color);
            }
        }
        Some(ChartPiece::ErrorBars(place)) => {
            let (at, own) = series_at(chart, place).ok_or(GONE)?;
            chart.plots[at].series[own].error_bars.iter_mut().for_each(|bars| look.paint(&mut bars.paint));
        }
        Some(ChartPiece::Trendline { series: place, line }) => {
            let (at, own) = series_at(chart, place).ok_or(GONE)?;
            let paint = &mut chart.plots[at].series[own].trendlines.get_mut(line).ok_or(GONE)?.paint;
            // One that states nothing is drawn with round dots, a point and a half wide.
            if *paint == ChartPaint::default() {
                (paint.width, paint.dash) = (Some(19_050), Some("sysDot".into()));
            }
            look.paint(paint);
        }
        Some(ChartPiece::DropLines) => plots(chart, |plot| vec![&mut plot.drop_paint]),
        Some(ChartPiece::HighLowLines) => plots(chart, |plot| vec![&mut plot.high_low_paint]),
        Some(ChartPiece::UpDownBars) => plots(chart, |plot| vec![&mut plot.up_paint, &mut plot.down_paint]),
    }
    Ok(())
}

/// The part as the chart's style has it.
fn matched(chart: &mut Chart, piece: Option<ChartPiece>) -> Result<(), String> {
    const GONE: &str = "This part of the chart no longer exists.";
    let Some(piece) = piece else {
        crate::chart_styles::clear(chart);
        return Ok(());
    };
    let plain = crate::chart_styles::matching(chart);
    let element = |chart: &mut Chart, key: String| {
        match plain.element_paint.get(&key) {
            Some(paint) => drop(chart.element_paint.insert(key.clone(), paint.clone())),
            None => drop(chart.element_paint.remove(&key)),
        }
        match plain.element_text.get(&key) {
            Some(text) => drop(chart.element_text.insert(key, text.clone())),
            None => drop(chart.element_text.remove(&key)),
        }
    };
    let ours = |place: usize| -> Result<(usize, usize), String> { series_at(&plain, place).ok_or_else(|| GONE.into()) };
    match piece {
        ChartPiece::Title => element(chart, "title".into()),
        ChartPiece::Legend => element(chart, "legend".into()),
        ChartPiece::LegendEntry(_) => {}
        ChartPiece::AxisTitle(id) => element(chart, format!("axis-title:{id}")),
        ChartPiece::PlotArea => {
            (chart.plot_fill, chart.plot_paint, chart.plot_border) = (plain.plot_fill.clone(), plain.plot_paint.clone(), plain.plot_border.clone());
        }
        ChartPiece::DataTable => chart.data_table.clone_from(&plain.data_table),
        ChartPiece::Axis(id) | ChartPiece::Gridlines { axis: id, .. } => {
            let own = plain.axes.iter().find(|axis| axis.id == id).ok_or(GONE)?;
            let axis = chart.axes.iter_mut().find(|axis| axis.id == id).ok_or(GONE)?;
            match piece {
                ChartPiece::Axis(_) => {
                    (axis.paint, axis.line_color, axis.line_hidden) = (own.paint.clone(), own.line_color.clone(), own.line_hidden);
                    element(chart, format!("axis:{id}"));
                }
                ChartPiece::Gridlines { minor: true, .. } => axis.minor_gridlines = axis.minor_gridlines.as_ref().map(|_| own.minor_gridlines.clone().unwrap_or_default()),
                _ => {
                    axis.major_gridlines = axis.major_gridlines.as_ref().map(|_| own.major_gridlines.clone().unwrap_or_default());
                    axis.major_gridline_color.clone_from(&own.major_gridline_color);
                }
            }
        }
        ChartPiece::Series(place) => {
            let (at, own) = ours(place)?;
            let before: usize = plain.plots[..at].iter().map(|plot| plot.series.len()).sum();
            crate::chart_styles::clear_series(chart, before + own);
        }
        ChartPiece::Point { series: place, point } => {
            let (at, own) = ours(place)?;
            let style = plain.plots[at].series[own].points.iter().find(|(own, _)| *own == point).map(|(_, paint)| paint.clone());
            let points = &mut chart.plots[at].series[own].points;
            points.retain(|(own, _)| *own != point);
            points.extend(style.map(|paint| (point, paint)));
            points.sort_by_key(|(own, _)| *own);
        }
        ChartPiece::Labels(place) => {
            let (at, own) = ours(place)?;
            let style = plain.plots[at].series[own].labels.clone().unwrap_or_default();
            let labels = chart.plots[at].series[own].labels.as_mut().ok_or(GONE)?;
            (labels.paint, labels.text) = (style.paint, style.text);
        }
        ChartPiece::Label { series: place, point } => {
            let (at, own) = ours(place)?;
            let whole = chart.plots[at].series[own].labels.clone().ok_or(GONE)?;
            let label = own_label(chart, place, point)?;
            (label.paint, label.text) = (whole.paint, whole.text);
        }
        ChartPiece::ErrorBars(place) => {
            let (at, own) = ours(place)?;
            for (bars, style) in chart.plots[at].series[own].error_bars.iter_mut().zip(&plain.plots[at].series[own].error_bars) {
                bars.paint.clone_from(&style.paint);
            }
        }
        ChartPiece::Trendline { series: place, line } => {
            let (at, own) = ours(place)?;
            let style = plain.plots[at].series[own].trendlines.get(line).ok_or(GONE)?.paint.clone();
            chart.plots[at].series[own].trendlines.get_mut(line).ok_or(GONE)?.paint = style;
        }
        ChartPiece::DropLines | ChartPiece::HighLowLines | ChartPiece::UpDownBars => {
            for (plot, style) in chart.plots.iter_mut().zip(&plain.plots) {
                match piece {
                    ChartPiece::DropLines => plot.drop_paint.clone_from(&style.drop_paint),
                    ChartPiece::HighLowLines => plot.high_low_paint.clone_from(&style.high_low_paint),
                    _ => (plot.up_paint, plot.down_paint) = (style.up_paint.clone(), style.down_paint.clone()),
                }
            }
        }
    }
    Ok(())
}

/// A row of Select Data: one of the series the chart has, by its place in their order, or a new one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeriesEntry {
    /// The series it is, or none for a new one.
    pub was: Option<usize>,
    /// Its name, categories and values as a `SERIES` formula has them: references, `"text"` or `{1,2}`. A name may also
    /// stand without quotes.
    pub texts: [String; 3],
    /// Whether the chart draws it.
    pub shown: bool,
    /// The sizes of a bubble series. With an empty text all bubbles are one size.
    pub sizes: String,
}

/// How many values these are.
fn count(host: &HostState, sheet: SheetId, data: Option<&calc_doc_model::ChartData>) -> usize {
    data.map_or(0, |data| host.chart_data_values(data, calc_value::CellKey::new(sheet, 1, 1).expect("A1 is a cell"), None).0.len())
}

/// Whether a series of so many points can have this trendline.
fn check_trendline(line: &ChartTrendline, points: usize) -> Result<(), String> {
    let number = |text: &Option<String>| text.as_ref().is_none_or(|text| text.parse::<f64>().is_ok_and(f64::is_finite));
    let distance = |text: &Option<String>| number(text) && text.as_ref().is_none_or(|text| !text.starts_with('-'));
    match line.kind.as_str() {
        "poly" if !line.order.is_some_and(|order| (2..=6).contains(&order)) => return Err("The order must be a whole number between 2 and 6.".into()),
        "movingAvg" if !line.period.is_some_and(|period| period >= 2 && period as usize <= points.max(2)) => {
            return Err(format!("The period must be a whole number between 2 and {}.", points.max(2)));
        }
        "linear" | "exp" | "log" | "power" | "poly" | "movingAvg" => {}
        _ => return Err("Choose one of the kinds of trendline.".into()),
    }
    if !distance(&line.forward) || !distance(&line.backward) {
        return Err("The forecast must be a number that is not negative.".into());
    }
    if !number(&line.intercept) {
        return Err("The intercept must be a number.".into());
    }
    if line.name.as_ref().is_some_and(|name| name.chars().count() > 255) {
        return Err("The name of a trendline has at most 255 characters.".into());
    }
    Ok(())
}

/// The rows of Select Data after the series at `place` got this `SERIES` formula.
fn rewritten(held: &Chart, place: usize, formula: &str) -> Result<Vec<SeriesEntry>, String> {
    let parts = chart::series_arguments(formula).filter(|parts| matches!(parts.len(), 4 | 5))
        .ok_or("A series has the formula =SERIES(name, labels, values, order).")?;
    let all: Vec<_> = held.plots.iter().flat_map(|plot| &plot.series).collect();
    let mut entries: Vec<_> = held.series_order().into_iter().filter_map(|at| all.get(at)).enumerate().map(|(at, series)| {
        SeriesEntry { was: Some(at), texts: chart::series_texts(series), shown: !series.filtered, sizes: chart::sizes_text(series) }
    }).collect();
    if place >= entries.len() {
        return Err("The series no longer exists.".into());
    }
    let mut own = entries.remove(place);
    own.texts = [parts[0].clone(), parts[1].clone(), parts[2].clone()];
    if let Some(sizes) = parts.get(4) {
        own.sizes.clone_from(sizes);
    }
    let order: usize = parts[3].parse().ok().filter(|order| *order > 0).ok_or("The last part of a series is its place among the series, from 1.")?;
    entries.insert((order - 1).min(entries.len()), own);
    Ok(entries)
}

/// Select Data: the chart with these series, in this order.
fn with_series(host: &HostState, sheet: SheetId, held: &Chart, entries: &[SeriesEntry]) -> Result<Chart, String> {
    const GONE: &str = "The chart's series changed meanwhile. Open the dialog again.";
    if chart::file_held(host, &held.part) && !host.axis_edits.is_empty() {
        return Err("Save and reopen before changing the chart's series after inserting or deleting rows or columns.".into());
    }
    let mut changed = held.clone();
    let order: Vec<u32> = held.series_order().into_iter()
        .filter_map(|place| held.plots.iter().flat_map(|plot| &plot.series).nth(place)).map(|series| series.index).collect();
    let mut kept = Vec::new();
    for entry in entries {
        let index = entry.was.map(|was| order.get(was).copied().ok_or(GONE)).transpose()?;
        if index.is_some_and(|index| kept.contains(&index)) {
            return Err(GONE.into());
        }
        kept.extend(index);
    }
    // The new ones come first, so that a plot whose old series all go is still there for them.
    let mut list = Vec::new();
    for entry in entries {
        let index = entry.was.map(|was| order[was]);
        let [name, categories, values] = &entry.texts;
        let texts = match index.and_then(|index| changed.plots.iter().flat_map(|plot| &plot.series).find(|series| series.index == index)) {
            Some(series) => chart::series_texts(series),
            None => Default::default(),
        };
        let name = (*name != texts[0]).then(|| chart::name_of_text(name)).transpose()?;
        let categories = (*categories != texts[1]).then(|| chart::source_of_text(categories, false)).transpose()?
            .map(|source| source.unwrap_or(crate::ChartSeriesSource::Reference(String::new())));
        let values = (*values != texts[2]).then(|| chart::source_of_text(values, true)).transpose()?
            .map(|source| source.ok_or("Every series needs values.")).transpose()?;
        let index = if index.is_none() || name.is_some() || categories.is_some() || values.is_some() {
            let plot = index.and_then(|index| changed.plots.iter().position(|plot| plot.series.iter().any(|series| series.index == index))).unwrap_or(0);
            chart::put_series(host, sheet, &mut changed, plot, index, name, categories, values)?
        } else {
            index.ok_or(GONE)?
        };
        // Only a bubble chart draws sizes.
        let series = changed.plots.iter_mut().filter(|plot| plot.kind == "bubbleChart").flat_map(|plot| &mut plot.series).find(|series| series.index == index);
        if let Some(series) = series
            && entry.sizes != chart::sizes_text(series)
        {
            series.bubble_sizes = chart::sizes_of_text(host, sheet, &entry.sizes, series.values.as_ref())?;
        }
        list.push((index, entry.shown));
    }
    for index in order.iter().filter(|index| !kept.contains(index)) {
        let place = changed.plots.iter().enumerate()
            .find_map(|(at, plot)| plot.series.iter().position(|series| series.index == *index).map(|own| (at, own)));
        let (at, own) = place.ok_or(GONE)?;
        remove_series(&mut changed, at, own);
    }
    let now: Vec<u32> = {
        let series: Vec<_> = changed.plots.iter().flat_map(|plot| &plot.series).map(|series| series.index).collect();
        changed.series_order().into_iter().map(|place| series[place]).collect()
    };
    let moved = !now.iter().eq(list.iter().map(|(index, _)| index));
    // The published format has no place on these charts for a series that is hidden.
    let can_hide = |plot: &ChartPlot| !matches!(plot.kind.as_str(), "pieChart" | "pie3DChart" | "ofPieChart" | "doughnutChart");
    for plot in &mut changed.plots {
        let hides = can_hide(plot);
        let rank = |index: u32| list.iter().position(|(own, _)| *own == index);
        for series in &mut plot.series {
            let at = rank(series.index).ok_or(GONE)?;
            series.filtered = !list[at].1;
            if series.filtered && !hides {
                return Err("The series of a pie or doughnut chart cannot be hidden. Remove the series instead.".into());
            }
            if moved {
                series.order = Some(at as u32).filter(|number| *number != series.index);
            }
        }
        if moved {
            plot.series.sort_by_key(|series| rank(series.index));
        }
    }
    Ok(changed)
}

/// Takes `piece` out of the chart, where that is no more than a change of the chart itself.
fn removed(chart: &mut Chart, piece: ChartPiece) -> Result<(), String> {
    const GONE: &str = "This part of the chart no longer exists.";
    let series = |chart: &Chart, place: usize| series_at(chart, place).ok_or(GONE);
    match piece {
        // A point goes with its series, as in Excel.
        ChartPiece::Series(place) | ChartPiece::Point { series: place, .. } => {
            let (at, own) = series(chart, place)?;
            remove_series(chart, at, own);
        }
        ChartPiece::Labels(place) => {
            let (at, own) = series(chart, place)?;
            let inherited = chart.plots[at].show_values.is_some() || chart.plots[at].labels.is_some();
            let series = &mut chart.plots[at].series[own];
            (series.show_values, series.value_labels_source_linked) = (None, false);
            series.labels = inherited.then(|| ChartLabels { deleted: true, ..Default::default() });
        }
        ChartPiece::Label { series: place, point } => *own_label(chart, place, point)? = ChartLabels { deleted: true, ..Default::default() },
        ChartPiece::ErrorBars(place) => {
            let (at, own) = series(chart, place)?;
            chart.plots[at].series[own].error_bars.clear();
        }
        ChartPiece::Trendline { series: place, line } => {
            let (at, own) = series(chart, place)?;
            let lines = &mut chart.plots[at].series[own].trendlines;
            if line >= lines.len() {
                return Err(GONE.into());
            }
            lines.remove(line);
        }
        ChartPiece::Axis(id) => chart.axes.iter_mut().find(|axis| axis.id == id).ok_or(GONE)?.deleted = true,
        ChartPiece::AxisTitle(id) => {
            let axis = chart.axes.iter_mut().find(|axis| axis.id == id).ok_or(GONE)?;
            (axis.title, axis.title_formula) = (None, None);
        }
        ChartPiece::Gridlines { axis: id, minor } => {
            let axis = chart.axes.iter_mut().find(|axis| axis.id == id).ok_or(GONE)?;
            if minor { axis.minor_gridlines = None } else { (axis.major_gridlines, axis.major_gridline_color) = (None, None) }
        }
        ChartPiece::LegendEntry(entry) => {
            chart.legend_hidden.insert(entry);
        }
        ChartPiece::DropLines => chart.plots.iter_mut().for_each(|plot| plot.drop_lines = false),
        ChartPiece::HighLowLines => chart.plots.iter_mut().for_each(|plot| plot.high_low_lines = false),
        ChartPiece::UpDownBars => chart.plots.iter_mut().for_each(|plot| plot.up_down_bars = false),
        ChartPiece::PlotArea => return Err("The plot area cannot be deleted.".into()),
        ChartPiece::Title | ChartPiece::Legend | ChartPiece::DataTable => return Err(GONE.into()),
    }
    chart::forget_removed(chart);
    Ok(())
}

/// Whether a plot can have lines and bars between its points: drop lines, high-low lines and up/down bars.
pub fn plot_lines(plot: &ChartPlot) -> [bool; 3] {
    let plain = matches!(plot.grouping.as_deref(), None | Some("standard"));
    let line = plain && plot.kind == "lineChart";
    [line || plain && plot.kind == "areaChart", line, line]
}

/// Whether the series of a plot can have error bars, and whether they can have trendlines.
pub fn series_lines(plot: &ChartPlot) -> [bool; 2] {
    let points = matches!(plot.kind.as_str(), "scatterChart" | "bubbleChart");
    let marks = matches!(plot.kind.as_str(), "barChart" | "lineChart" | "areaChart");
    let grouping = plot.grouping.as_deref();
    [
        points || marks && grouping != Some("percentStacked"),
        points || marks && !matches!(grouping, Some("stacked" | "percentStacked")),
    ]
}

/// The plot of one series in a combination chart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeriesPlot {
    /// `barChart` (upright), `lineChart` or `areaChart`.
    pub plot: &'static str,
    /// `clustered` or `standard`, `stacked`, `percentStacked`.
    pub grouping: &'static str,
    /// Its values are read on the axis at the right.
    pub secondary: bool,
}

/// Whether a plot's values are read on the secondary axis: on one that stands at the right while others are at the left.
pub fn on_secondary(chart: &Chart, plot: &calc_doc_model::ChartPlot) -> bool {
    let first = chart.plots.iter().map(|plot| &plot.axis_ids)
        .find(|ids| ids.iter().any(|id| chart.axes.iter().any(|axis| axis.id == *id && axis.kind == "valAx" && axis.position.as_deref() == Some("l"))));
    first.is_some_and(|ids| *ids != plot.axis_ids)
}

/// Where Excel offers the data labels of a plot. A plot of another kind shows them at one place only.
pub fn label_places(kind: &str, grouping: Option<&str>) -> &'static [&'static str] {
    match kind {
        "barChart" if matches!(grouping, Some("stacked" | "percentStacked")) => &["ctr", "inEnd", "inBase"],
        "barChart" => &["ctr", "inEnd", "inBase", "outEnd"],
        "lineChart" | "scatterChart" | "bubbleChart" | "stockChart" => &["ctr", "l", "r", "t", "b"],
        "pieChart" => &["ctr", "inEnd", "outEnd", "bestFit"],
        _ => &[],
    }
}

fn axes_of_2016(chart: &Chart) -> bool {
    chart.plots.iter().any(|plot| plot.kind.starts_with("cx:"))
}

/// The primary axis of `chart` that stands upright, or the one that lies flat. A pie has none.
pub fn primary_axis(chart: &Chart, vertical: bool) -> Option<&calc_doc_model::ChartAxis> {
    let ids = &chart.plots.first()?.axis_ids;
    // A combination keeps its plots in the order of their kinds: the primary axes are at the left and the bottom.
    let on = |own: bool| {
        chart.axes.iter().find(|axis| {
            let upright = matches!(axis.position.as_deref(), Some("l" | "r"));
            // The percentages of a Pareto chart are its secondary axis.
            if axes_of_2016(chart) && axis.position.as_deref() == Some("r") {
                return false;
            }
            upright == vertical && !axis.deleted == own && (chart.plots.len() > 1 || ids.contains(&axis.id))
                && (chart.plots.len() == 1 || matches!(axis.position.as_deref(), Some("l" | "b")))
        })
    };
    on(true).or_else(|| on(false))
}

/// Takes away what the plots cannot have: trendlines, error bars and lines of another kind of chart. Labels at a place
/// the plot does not offer go to its own place. Excel does not open a file that names another.
fn fit_marks(chart: &mut Chart) {
    if !calc_doc_model::ChartDataTable::offered(&chart.plots) {
        chart.data_table = None;
    }
    for plot in &mut chart.plots {
        let places = label_places(&plot.kind, plot.grouping.as_deref());
        if plot.kind.starts_with("cx:") {
            // These say their places in their own way.
            continue;
        }
        let line = plot.kind == "lineChart";
        if plot.kind != "stockChart" {
            plot.drop_lines &= line || plot.kind == "areaChart";
            plot.high_low_lines &= line;
            plot.up_down_bars &= line;
        }
        let [bars, trends] = series_lines(plot);
        for series in &mut plot.series {
            if !bars && plot.grouping.as_deref() != Some("percentStacked") {
                series.error_bars.clear();
            }
            if !trends && plot.kind != "stockChart" {
                series.trendlines.clear();
            }
        }
        for labels in plot.series.iter_mut().filter_map(|series| series.labels.as_mut()) {
            let points = labels.points.iter_mut().map(|(_, labels)| &mut labels.position);
            for position in points.chain([&mut labels.position]) {
                if position.as_deref().is_some_and(|at| !places.contains(&at)) {
                    *position = None;
                }
            }
        }
    }
}

/// `chart` in place of the one with `part`, checked as the saver writes it.
pub(crate) fn replaced(host: &HostState, sheet: SheetId, part: &str, chart: Chart) -> Result<Vec<CellEdit>, String> {
    let mut charts = host.model().definitions().charts(sheet).to_vec();
    let held = charts.iter_mut().find(|held| held.part == part).ok_or("The chart no longer exists.")?;
    if *held == chart {
        return Ok(Vec::new());
    }
    *held = chart;
    host.loaded()
        .check_chart_set_on(sheet, &charts, chart::is_chart_sheet(host, sheet))
        .map_err(|error| error.to_string())?;
    Ok(vec![CellEdit::Charts { sheet, charts }])
}

/// The chart drawn from `area`, its series along rows when `rows` says so. The kind, title and looks stay. A series
/// that stays in its place keeps its look.
///
/// `follow`: a look goes with the row or column the series had before, and not with its place, as a macro has it
/// (Excel 16.0.20729).
pub(crate) fn plotted(host: &HostState, sheet: SheetId, chart: &Chart, area: GridArea, rows: Option<bool>, follow: bool) -> Result<Chart, String> {
    let mut layout = source_layout(host, area, rows, None);
    let shape = chart.plots.first().map_or(SourceShape::Series, SourceShape::of_plot);
    chart::with_x_values(shape, area, &mut layout);
    let fail = |reason: &str| reason.to_owned();
    let fresh = chart::make_series(host, area, shape, layout.rows, layout.headers, layout.categories, &fail)?;
    let [plot] = chart.plots.as_slice() else {
        return Err("The data of a combination chart cannot be replaced yet (dc-sei2d).".into());
    };
    if plot.kind == "stockChart" && fresh.len() != plot.series.len() {
        return Err(if matches!(fresh.len(), 3 | 4) {
            "Insert a new stock chart: this one cannot gain or lose the opening prices yet (dc-zjsg).".into()
        } else {
            STOCK_SERIES.into()
        });
    }
    if !host.axis_edits.is_empty() && chart::file_held(host, &chart.part) {
        return Err("Save and reopen before changing the chart's data after inserting or deleting rows or columns (dc-zjsg)".into());
    }
    let mut changed = chart.clone();
    // An index the file holds keeps its meaning; a series that comes in takes the next one.
    let stored = host.loaded().model().definitions().charts(sheet);
    let mut index = stored.iter().filter(|held| held.part == chart.part).chain([chart])
        .flat_map(|held| held.plots.iter().flat_map(|plot| plot.series.iter()))
        .map(|series| series.index + 1).max().unwrap_or(0);
    let old = std::mem::take(&mut changed.plots[0].series);
    // The same cells stay as the file holds them.
    let read = |held: &Option<calc_doc_model::ChartData>, fresh: Option<calc_doc_model::ChartData>| match (held, &fresh) {
        (Some(old), Some(new)) if old.formula.is_some() && old.formula == new.formula => held.clone(),
        _ => fresh,
    };
    let mut unique = changed.unique_next;
    let own = changed.drawing_id.is_some();
    let origin = calc_value::CellKey::new(sheet, 1, 1).expect("A1 is a cell");
    let line = |series: &calc_doc_model::ChartSeries| match host.resolve_reference_text(origin, series.values.as_ref()?.formula.as_deref()?.trim_start_matches('=')) {
        crate::ReferenceTarget::Area(area) if area.row_count() == 1 && area.column_count() > 1 => Some((area.sheet(), true, area.first().row())),
        crate::ReferenceTarget::Area(area) if area.column_count() == 1 && area.row_count() > 1 => Some((area.sheet(), false, area.first().column())),
        _ => None,
    };
    let held_by = |at: usize, series: &calc_doc_model::ChartSeries| {
        if follow { line(series).and_then(|own| old.iter().find(|held| line(held) == Some(own))) } else { old.get(at) }
    };
    // A macro's new series takes the first index that no other has, and so the color of that place.
    let mut taken: std::collections::BTreeSet<u32> = fresh.iter().enumerate().filter_map(|(at, series)| held_by(at, series)).map(|held| held.index).collect();
    changed.plots[0].series = fresh.into_iter().enumerate().map(|(at, series)| match held_by(at, &series) {
        Some(held) => {
            let same_cells = held.categories.as_ref().map(|held| &held.formula) == series.categories.as_ref().map(|fresh| &fresh.formula);
            calc_doc_model::ChartSeries {
                name: read(&held.name, series.name),
                categories: read(&held.categories, series.categories),
                values: read(&held.values, series.values),
                bubble_sizes: read(&held.bubble_sizes, series.bubble_sizes),
                outer_levels: if same_cells { held.outer_levels.clone() } else { series.outer_levels },
                ..held.clone()
            }
        }
        None => {
            let last = old.last().filter(|_| !follow);
            let mut made = calc_doc_model::ChartSeries {
                index,
                unique_id: own.then_some(unique),
                smooth: last.is_some_and(|last| last.smooth),
                marker: last.and_then(|last| last.marker.clone()).filter(|marker| marker.symbol.as_deref() == Some("none")),
                labels: last.and_then(|last| last.labels.clone()),
                ..series
            };
            // It is drawn as the series before it.
            let mut plain = last.cloned().unwrap_or_default();
            chart::interface_points(&plot.kind, &mut plain);
            if last.is_some_and(|last| (&last.marker, &last.paint) == (&plain.marker, &plain.paint)) {
                chart::interface_points(&plot.kind, &mut made);
            }
            if follow {
                made.index = (0..).find(|index| taken.insert(*index)).expect("fewer series than numbers");
            }
            index += 1;
            unique += 1;
            made
        }
    }).collect();
    if own {
        changed.unique_next = unique;
    }
    Ok(changed)
}

/// The chart as another kind: its plots and axes are made anew. One the file holds is rewritten where the saver can do
/// that; else a new chart takes its place, under its name.
/// A kind of chart in space: the flat kind whose series and axes it has, its plot and how its series stand.
struct InSpace {
    flat: &'static str,
    plot: &'static str,
    grouping: Option<&'static str>,
}

impl InSpace {
    fn of(kind: &str) -> Option<Self> {
        let (flat, plot, grouping) = match kind {
            "column-3d" => ("column", "bar3DChart", "clustered"),
            "column-3d-stacked" => ("column-stacked", "bar3DChart", "stacked"),
            "column-3d-percent" => ("column-percent", "bar3DChart", "percentStacked"),
            "column-3d-deep" => ("column", "bar3DChart", "standard"),
            "bar-3d" => ("bar", "bar3DChart", "clustered"),
            "bar-3d-stacked" => ("bar-stacked", "bar3DChart", "stacked"),
            "bar-3d-percent" => ("bar-percent", "bar3DChart", "percentStacked"),
            "line-3d" => ("line", "line3DChart", "standard"),
            "area-3d" => ("area", "area3DChart", "standard"),
            "area-3d-stacked" => ("area-stacked", "area3DChart", "stacked"),
            "area-3d-percent" => ("area-percent", "area3DChart", "percentStacked"),
            "pie-3d" => return Some(Self { flat: "pie", plot: "pie3DChart", grouping: None }),
            "pie-of-pie" | "bar-of-pie" => return Some(Self { flat: "pie", plot: "ofPieChart", grouping: None }),
            "surface" | "surface-wireframe" => return Some(Self { flat: "area", plot: "surface3DChart", grouping: None }),
            "contour" | "contour-wireframe" => return Some(Self { flat: "area", plot: "surfaceChart", grouping: None }),
            _ => return None,
        };
        Some(Self { flat, plot, grouping: Some(grouping) })
    }

    /// Makes the flat chart one in space, seen from where Excel puts a new one.
    fn raise(&self, chart: &mut Chart, kind: &str) {
        let Some(plot) = chart.plots.first_mut() else { return };
        plot.kind = self.plot.into();
        plot.grouping = self.grouping.map(str::to_owned);
        plot.bar_overlap = 0;
        plot.series.iter_mut().for_each(|series| series.marker = None);
        if self.plot == "ofPieChart" {
            plot.bar_gap = 150;
            let kind = if kind == "bar-of-pie" { "bar" } else { "pie" };
            for (setting, value) in [("ofPieType", kind), ("secondPieSize", "75"), ("serLines", "1")] {
                plot.settings.insert(setting.into(), value.into());
            }
            return;
        }
        let surface = self.plot.starts_with("surface");
        plot.wireframe = kind.ends_with("-wireframe");
        let deep = surface || self.grouping == Some("standard");
        if self.plot == "bar3DChart" {
            plot.settings.insert("shape".into(), "box".into());
        }
        if surface || self.grouping.is_some() {
            // The third axis has the names of the series; a chart without one says 0.
            plot.axis_ids.truncate(2);
            plot.axis_ids.push(if deep { DEPTH_AXIS } else { 0 });
        }
        let crossed = plot.axis_ids.get(1).copied();
        chart.axes.retain(|axis| axis.kind != "serAx");
        if deep {
            chart.axes.push(calc_doc_model::ChartAxis {
                id: DEPTH_AXIS,
                cross_axis: crossed,
                kind: "serAx".into(),
                position: Some("b".into()),
                ..Default::default()
            });
        }
        // As Excel 16.0.20729 puts them.
        let view = match self.plot {
            "pie3DChart" => ["30", "0", "100", "0"],
            "bar3DChart" => ["15", "20", "100", "1"],
            "surfaceChart" => ["90", "0", "100", "0"],
            _ => ["15", "20", "100", "0"],
        };
        for (setting, value) in ["rotX", "rotY", "depthPercent", "rAngAx"].into_iter().zip(view) {
            if self.plot == "line3DChart" && setting == "depthPercent" {
                continue;
            }
            chart.settings.entry(format!("view3D/{setting}")).or_insert_with(|| value.into());
        }
        for wall in ["floor", "sideWall", "backWall"] {
            chart.settings.entry(format!("{wall}/thickness")).or_insert_with(|| "0".into());
        }
    }
}

/// The number of a third axis; a new chart's others have 1 to 4.
const DEPTH_AXIS: u32 = 5;

fn as_kind(host: &HostState, sheet: SheetId, held: &Chart, kind: &str) -> Result<Vec<CellEdit>, String> {
    let space = InSpace::of(kind);
    let wanted = kind;
    let kind = space.as_ref().map_or(kind, |space| space.flat);
    let stood = held.plots.iter().any(|plot| plot.kind.contains("3D") || matches!(plot.kind.as_str(), "ofPieChart" | "surfaceChart"));
    let fail = |reason: &str| reason.to_owned();
    let in_file = held.copy_of.is_some() || chart::file_held(host, &held.part) && !held.made;
    if in_file && held.plots.len() == 1 && space.is_none() && !stood {
        let (plain, stacked) = kind.strip_suffix("-stacked").map_or((kind, false), |plain| (plain, true));
        let rewritten = chart::prepare_type(host, sheet, host.revision().get(), &held.part, 0, plain, stacked);
        if let Ok(edits) = rewritten {
            let Some(CellEdit::Charts { charts, .. }) = edits.into_iter().next() else { return Ok(Vec::new()) };
            let mut changed = charts.into_iter().find(|chart| chart.part == held.part).ok_or("The chart no longer exists.")?;
            fit_marks(&mut changed);
            return replaced(host, sheet, &held.part, changed);
        }
    }
    if in_file {
        if !host.axis_edits.is_empty() {
            return Err("Save and reopen before changing the chart's type after inserting or deleting rows or columns (dc-zjsg)".into());
        }
    }
    let modern = |plot: &str| plot.starts_with("cx:");
    let was_modern = held.plots.iter().any(|plot| modern(&plot.kind));
    let (shape, before) = (SourceShape::of(kind), held.plots.first().map_or(SourceShape::Series, SourceShape::of_plot));
    let mut series: Vec<_> = held.plots.iter().flat_map(|plot| plot.series.iter().cloned()).collect();
    if round(held) {
        // The white lines between slices are the pie's and not the series' own.
        for series in series.iter_mut().filter(|series| series.line.color.as_deref() == Some("FFFFFF")) {
            series.line = Default::default();
            (series.paint.line, series.paint.width) = (None, None);
        }
    }
    series.sort_by_key(|series| series.index);
    let mut unique = held.unique_next;
    if shape != before && !series.is_empty() {
        // The new kind reads the same cells in its own way: a scatter chart takes the first as X values and not as names.
        let (rows, area) = host.chart_source_of(sheet, held).ok_or("Select the chart's data before you choose this kind.")?;
        let mut layout = source_layout(host, area, Some(rows), None);
        chart::with_x_values(shape, area, &mut layout);
        let fresh = chart::make_series(host, area, shape, layout.rows, layout.headers, layout.categories, &fail)?;
        let mut index = series.iter().map(|series| series.index + 1).max().unwrap_or(0);
        series = fresh.into_iter().enumerate().map(|(at, fresh)| match series.get(at) {
            Some(held) => calc_doc_model::ChartSeries {
                name: fresh.name,
                categories: fresh.categories,
                values: fresh.values,
                bubble_sizes: fresh.bubble_sizes,
                outer_levels: fresh.outer_levels,
                ..held.clone()
            },
            None => {
                let made = calc_doc_model::ChartSeries { index, unique_id: held.drawing_id.map(|_| unique), ..fresh };
                (index, unique) = (index + 1, unique + 1);
                made
            }
        }).collect();
    }
    let new_modern = matches!(kind, "treemap" | "sunburst" | "histogram" | "pareto" | "box-whisker" | "waterfall" | "funnel");
    for series in &mut series {
        // The new kind has its plain look: no smoothed line, no markers of its own.
        (series.smooth, series.marker) = (false, None);
        series.paint.no_line = shape == SourceShape::Points;
        series.exploded.clear();
        if in_file {
            // A new part says colors as RGB, and each series' own color goes by its place.
            series.paint = calc_doc_model::ChartPaint { no_line: series.paint.no_line, ..Default::default() };
            series.fill = series.fill.take().filter(|fill| fill.len() == 6 && fill.bytes().all(|b| b.is_ascii_hexdigit()));
        }
        if before == SourceShape::Bubbles && series.paint.alpha.is_some() {
            // Only bubbles let through what lies behind them.
            (series.paint.fill, series.paint.alpha) = (None, None);
        }
        if was_modern {
            series.labels = None;
        }
        if new_modern {
            // The files of these charts say nothing else of a series.
            *series = calc_doc_model::ChartSeries {
                index: series.index,
                unique_id: series.unique_id,
                name: series.name.take(),
                categories: series.categories.take(),
                values: series.values.take(),
                ..Default::default()
            };
        }
    }
    let combo = kind.starts_with("combo");
    if combo && series.len() < 2 {
        return Err("Select at least two series for a combination chart.".into());
    }
    if kind == "stock" && !matches!(series.len(), 3 | 4) {
        return Err(STOCK_SERIES.into());
    }
    let count = if combo { series.len() as u32 } else { 0 };
    let shown = host.shown_chart_title(sheet, held);
    // The charts of 2016 say their title's text, and that text alone is a title nobody wrote.
    let (title, automatic) = if new_modern {
        (shown, false)
    } else if was_modern && held.title.as_deref() == Some("Chart Title") {
        (None, true)
    } else {
        let title = if held.title_formula.is_some() { shown.clone() } else { held.title.clone() };
        let automatic = shown.is_some() && title.is_none();
        (title, automatic)
    };
    let new = chart::NewChart {
        anchor: held.anchor,
        drawing_id: None,
        unique_start: unique,
        title: title.clone(),
        auto_title_deleted: !new_modern && title.is_none() && !automatic,
        legend: held.legend.is_some(),
        // A chart made on the page states its looks, its border among them.
        styled: in_file || held.area_border.color.is_some(),
    };
    let edits = chart::assemble(host, sheet, kind, series, count, new, &fail)?;
    let Some(CellEdit::Charts { mut charts, .. }) = edits.into_iter().next() else { return Ok(Vec::new()) };
    let fresh = charts.pop().ok_or("The chart no longer exists.")?;
    let auto_title_deleted = title.is_none() && !automatic;
    let mut changed = if in_file || new_modern || was_modern {
        // Only what the file of such a chart keeps.
        let mut looks = held.clone();
        if in_file {
            // Colors of the theme become what they are now: the new part says colors as RGB.
            let view = host.charts(sheet).0.into_iter().find(|view| view.part == held.part).ok_or("The chart cannot be read.")?;
            let border = |paint: &chart::PaintView| calc_doc_model::ChartBorder {
                none: paint.no_line,
                color: paint.line.clone(),
                dash: paint.dash.clone(),
                width: paint.width.map(|pixels| (pixels * 9525.).round() as u32),
            };
            (looks.area_fill, looks.area_border) = (view.area_paint.fill.clone(), border(&view.area_paint));
            (looks.plot_fill, looks.plot_border) = (view.plot_paint.fill.clone(), border(&view.plot_paint));
            (looks.text_style, looks.element_text) = (view.text_style, view.element_text);
            looks.data_table = view.data_table;
        }
        if was_modern {
            // Its texts and its outline are in the style part of its kind, and a new chart states its own.
            looks.text_style = fresh.text_style.clone();
            looks.element_text = fresh.element_text.clone();
            if looks.area_border == Default::default() {
                looks.area_border = fresh.area_border.clone();
            }
        }
        let mut element_text = looks.element_text;
        if new_modern {
            // The size and weight of the title is all such a chart keeps of its texts.
            element_text.retain(|target, _| target == "title");
            for style in element_text.values_mut() {
                *style = calc_doc_model::ChartTextStyle { size: style.size, bold: style.bold, ..Default::default() };
            }
            looks.area_border.dash = None;
        }
        Chart {
            name: held.name.clone(),
            hidden: held.hidden,
            prints: held.prints,
            anchor: held.anchor,
            edit_as: held.edit_as.clone(),
            part: if in_file { fresh.part.clone() } else { held.part.clone() },
            drawing_id: if in_file { Some(host.next_drawing_id(sheet)) } else { held.drawing_id },
            unique_next: unique,
            // The files of the charts of 2016 get their title's text alone.
            title_formula: held.title_formula.clone().filter(|_| !new_modern),
            title,
            auto_title_deleted,
            legend: held.legend.clone().map(|at| if new_modern && at == "tr" { "r".into() } else { at }),
            looks: calc_doc_model::ChartLooks { titled: automatic, na_as_blank: true, ..Default::default() },
            element_text: if element_text.contains_key("title") { element_text } else { fresh.element_text.clone() },
            text_style: if new_modern { Default::default() } else { looks.text_style },
            data_table: looks.data_table,
            area_fill: looks.area_fill,
            area_border: looks.area_border,
            plot_fill: looks.plot_fill.filter(|_| !new_modern),
            plot_border: if new_modern { Default::default() } else { looks.plot_border },
            ..fresh
        }
    } else {
        Chart { plots: fresh.plots, axes: fresh.axes, unique_next: unique, ..held.clone() }
    };
    // What the reader set on an axis goes along to the axis at the same side.
    let mut held_text = changed.element_text.clone();
    if changed.part != held.part {
        changed.element_text.retain(|target, _| matches!(target.as_str(), "title" | "legend"));
    }
    for vertical in [false, true] {
        let Some(old) = primary_axis(held, vertical).cloned() else { continue };
        let Some(id) = primary_axis(&changed, vertical).map(|axis| axis.id) else { continue };
        if let Some(axis) = changed.axes.iter_mut().find(|axis| axis.id == id) {
            axis.title = host.shown_axis_title(sheet, &old);
            (axis.title_formula, axis.deleted) = (old.title_formula.filter(|_| !new_modern), old.deleted);
        }
        if changed.part != held.part && let Some(style) = held_text.remove(&format!("axis:{}", old.id)) {
            changed.element_text.insert(format!("axis:{id}"), style);
        }
    }
    crate::chart::forget_removed(&mut changed);
    fit_marks(&mut changed);
    if stood && space.is_none() {
        changed.settings.retain(|key, _| !["view3D/", "floor/", "sideWall/", "backWall/"].iter().any(|own| key.starts_with(own)));
        ["floor", "sideWall", "backWall"].iter().for_each(|wall| drop(changed.element_paint.remove(*wall)));
    }
    if let Some(space) = space {
        if held.plots.first().is_some_and(|plot| plot.kind != space.plot) {
            // A pie is seen from another side than columns.
            changed.settings.retain(|key, _| !key.starts_with("view3D/"));
        }
        space.raise(&mut changed, wanted);
    }
    replaced(host, sheet, &held.part, changed)
}

/// The chart with each series in the plot given for it. The series keep their data; those that stay in a plot of the
/// same kind on the same axes keep its settings.
fn combined(host: &HostState, sheet: SheetId, held: &Chart, looks: &[SeriesPlot]) -> Result<Vec<CellEdit>, String> {
    let count = held.plots.iter().map(|plot| plot.series.len()).sum::<usize>();
    if looks.len() != count {
        return Err("The chart's series changed meanwhile. Open the dialog again.".into());
    }
    if looks.iter().all(|look| look.secondary) {
        return Err("At least one series must be on the primary axis.".into());
    }
    let together = |(at, look): (usize, &SeriesPlot)| looks[..at].iter()
        .all(|other| (other.plot, other.secondary) != (look.plot, look.secondary) || other.grouping == look.grouping);
    if !looks.iter().enumerate().all(together) {
        return Err("Series of one kind on one axis are all stacked in the same way.".into());
    }
    let upright = |plot: &calc_doc_model::ChartPlot| {
        matches!(plot.kind.as_str(), "lineChart" | "areaChart") || plot.kind == "barChart" && plot.bar_direction.as_deref() == Some("col")
    };
    let in_file = held.copy_of.is_some() || chart::file_held(host, &held.part) && !held.made;
    // A chart of another shape, or one of the file, is made anew as a combination first.
    let plain = !in_file && held.plots.iter().all(upright) && held.axes.iter().all(|axis| axis.id <= 4);
    let base = if plain { None } else {
        as_kind(host, sheet, held, "combo")?.into_iter().find_map(|edit| match edit {
            CellEdit::Charts { charts, .. } => charts.into_iter().find(|chart| chart.name == held.name),
            _ => None,
        })
    };
    let mut changed = base.unwrap_or_else(|| held.clone());
    let mut series: Vec<_> = changed.plots.iter().flat_map(|plot| plot.series.iter().cloned()).collect();
    series.sort_by_key(|series| series.order.unwrap_or(series.index));
    let mut plots: Vec<calc_doc_model::ChartPlot> = Vec::new();
    for (series, look) in series.into_iter().zip(looks) {
        let axis_ids = if look.secondary { vec![3, 4] } else { vec![1, 2] };
        let same = |plot: &&mut calc_doc_model::ChartPlot| {
            plot.kind == look.plot && plot.grouping.as_deref() == Some(look.grouping) && plot.axis_ids == axis_ids
        };
        if let Some(plot) = plots.iter_mut().find(same) {
            plot.series.push(series);
            continue;
        }
        let kept = changed.plots.iter()
            .find(|plot| plot.kind == look.plot && plot.grouping.as_deref() == Some(look.grouping) && plot.axis_ids == axis_ids);
        let bars = look.plot == "barChart";
        let made = || calc_doc_model::ChartPlot {
            kind: look.plot.into(),
            bar_direction: bars.then(|| "col".into()),
            grouping: Some(look.grouping.into()),
            axis_ids: axis_ids.clone(),
            bar_gap: if bars { 150 } else { 0 },
            bar_overlap: if bars && look.grouping != "clustered" { 100 } else { 0 },
            ..Default::default()
        };
        plots.push(calc_doc_model::ChartPlot { series: vec![series], ..kept.cloned().unwrap_or_else(made) });
    }
    // Areas lie behind columns and columns behind lines, as Excel writes a combination of two plots.
    plots.sort_by_key(|plot| (["areaChart", "barChart", "lineChart"].iter().position(|kind| *kind == plot.kind), plot.axis_ids[0]));
    changed.plots = plots;
    if looks.iter().any(|look| look.secondary) {
        for axis in chart::secondary_axes() {
            if !changed.axes.iter().any(|held| held.id == axis.id) {
                changed.axes.push(axis);
            }
        }
    } else {
        changed.axes.retain(|axis| axis.id <= 2);
    }
    fit_marks(&mut changed);
    replaced(host, sheet, &held.part, changed)
}

fn round(chart: &Chart) -> bool {
    chart.plots.iter().all(|plot| matches!(plot.kind.as_str(), "pieChart" | "doughnutChart" | "pie3DChart"))
}

const STOCK_SERIES: &str =
    "Select the high, low and closing prices for a stock chart, in that order, with or without the opening prices before them.";

fn design(host: &HostState, sheet: SheetId, held: &Chart, change: &ChartDesign) -> Result<Vec<CellEdit>, String> {
    let revision = host.revision().get();
    let part = held.part.as_str();
    // The common refusals: a protected sheet, a macro sheet, an XLSB workbook.
    chart::prepare_properties(host, sheet, revision, part, None, false, None)?;
    let axis = |vertical: bool| primary_axis(held, vertical).ok_or_else(|| match (primary_axis(held, !vertical), vertical) {
        (None, _) => "This kind of chart has no axes.".to_owned(),
        (_, true) => "This kind of chart has no vertical axis.".to_owned(),
        (_, false) => "This kind of chart has no horizontal axis.".to_owned(),
    });
    let modern = axes_of_2016(held);
    let with_axis = |id: u32, set: &dyn Fn(&mut calc_doc_model::ChartAxis)| {
        let mut changed = held.clone();
        changed.axes.iter_mut().filter(|axis| axis.id == id).for_each(set);
        replaced(host, sheet, part, changed)
    };
    match change {
        ChartDesign::Kind(kind) => as_kind(host, sheet, held, kind),
        ChartDesign::Series(looks) => combined(host, sheet, held, looks),
        ChartDesign::SwitchRowColumn => {
            let (rows, area) = host.chart_source_of(sheet, held)
                .ok_or("The data of this chart is too complex to switch its rows and columns.")?;
            replaced(host, sheet, part, plotted(host, sheet, held, area, Some(!rows), false)?)
        }
        ChartDesign::Source(area) => {
            let area = crate::chart_source::data_region(host, *area).ok_or("Select the cells the chart is drawn from.")?;
            replaced(host, sheet, part, plotted(host, sheet, held, area, None, false)?)
        }
        ChartDesign::Look(piece, look) => {
            let mut changed = held.clone();
            painted(&mut changed, *piece, look)?;
            replaced(host, sheet, part, changed)
        }
        ChartDesign::PartFormat { piece, looks, legend } => {
            let mut changed = held.clone();
            for look in looks {
                painted(&mut changed, *piece, look)?;
            }
            if let Some((place, over)) = legend {
                if changed.legend.is_none() {
                    return Err("This part of the chart no longer exists.".into());
                }
                if modern && *over != changed.looks.legend_over {
                    return Err("The legend of this kind of chart cannot lie over the plot.".into());
                }
                // A legend that someone moved goes back to a side of the chart.
                if changed.legend.as_ref() != Some(place) {
                    changed.legend = Some(place.clone());
                    changed.element_place.remove("legend");
                }
                changed.looks.legend_over = *over;
            }
            replaced(host, sheet, part, changed)
        }
        ChartDesign::MatchStyle(piece) => {
            let mut changed = held.clone();
            matched(&mut changed, *piece)?;
            replaced(host, sheet, part, changed)
        }
        ChartDesign::MoveLabel { series, point, by } => {
            if modern {
                return Err("The labels of this kind of chart cannot be moved.".into());
            }
            let mut changed = held.clone();
            let label = own_label(&mut changed, *series, *point)?;
            let was = |text: Option<&String>| text.and_then(|text| text.parse::<f64>().ok()).unwrap_or(0.);
            let (x, y) = (was(label.moved.as_ref().map(|(x, _)| x)), was(label.moved.as_ref().map(|(_, y)| y)));
            label.moved = Some(((x + f64::from(by[0]) / 1e6).to_string(), (y + f64::from(by[1]) / 1e6).to_string()));
            replaced(host, sheet, part, changed)
        }
        ChartDesign::Text(ChartPiece::Label { series, point }, text) => {
            let mut changed = held.clone();
            let label = own_label(&mut changed, *series, *point)?;
            // An empty text gives the label what it says by itself.
            label.source = (!text.is_empty()).then(|| calc_doc_model::ChartData { cache: vec![Some(text.clone())], ..Default::default() });
            label.fields = false;
            replaced(host, sheet, part, changed)
        }
        ChartDesign::Place(piece, place) => {
            let (name, sized) = match piece {
                ChartPiece::Title => ("title".to_owned(), false),
                ChartPiece::Legend => ("legend".to_owned(), true),
                ChartPiece::PlotArea => ("plot".to_owned(), true),
                ChartPiece::AxisTitle(id) => (format!("axis-title:{id}"), false),
                _ => return Err("Only a title, the legend and the plot area can be moved.".into()),
            };
            if modern {
                return Err("The parts of this kind of chart cannot be moved.".into());
            }
            let [left, top, width, height] = *place;
            if left.saturating_add(width) > 1_000_001 || top.saturating_add(height) > 1_000_001 || sized && (width == 0 || height == 0) {
                return Err("The part would not lie within the chart.".into());
            }
            let share = |at: u32| (f64::from(at) / 1e6).to_string();
            let edge = |at: u32| Some(calc_doc_model::ChartEdge { at: share(at), shifted: false });
            let mut changed = held.clone();
            changed.element_place.insert(name, calc_doc_model::ChartPlace {
                inner: false,
                x: edge(left),
                y: edge(top),
                width: sized.then(|| share(width)),
                height: sized.then(|| share(height)),
            });
            replaced(host, sheet, part, changed)
        }
        ChartDesign::SeriesSettings(place, settings) => replaced(host, sheet, part, set_series(held, *place, settings)?),
        ChartDesign::LabelSettings(place, settings) => replaced(host, sheet, part, set_labels(held, *place, settings)?),
        ChartDesign::AxisSettings(settings) => replaced(host, sheet, part, set_axis(host, sheet, held, settings)?),
        ChartDesign::Axes(shown) => {
            let ids: Vec<u32> = [false, true].into_iter().filter_map(|vertical| primary_axis(held, vertical)).map(|axis| axis.id).collect();
            if ids.is_empty() {
                return Err("This kind of chart has no axes.".into());
            }
            let mut changed = held.clone();
            changed.axes.iter_mut().filter(|axis| ids.contains(&axis.id)).for_each(|axis| axis.deleted = !shown);
            replaced(host, sheet, part, changed)
        }
        ChartDesign::NoGridlines => {
            let mut changed = held.clone();
            for axis in &mut changed.axes {
                (axis.major_gridlines, axis.minor_gridlines, axis.major_gridline_color) = Default::default();
            }
            replaced(host, sheet, part, changed)
        }
        ChartDesign::Layout(number) => {
            let titled = host.shown_chart_title(sheet, held).is_some();
            replaced(host, sheet, part, crate::chart_quick::laid_out(held, titled, *number)?)
        }
        ChartDesign::Style(style) => {
            if !crate::chart_styles::is_style(held, i64::from(*style)) {
                return Err("This kind of chart does not have that style.".into());
            }
            let mut changed = held.clone();
            crate::chart_styles::restyle(&mut changed, Some(*style), None);
            replaced(host, sheet, part, changed)
        }
        ChartDesign::Colors(colors) => {
            if !crate::chart_styles::is_color(i64::from(*colors)) {
                return Err("Choose one of the palettes.".into());
            }
            if crate::chart_styles::styles_of(held).is_empty() {
                return Err("DNA Calc does not know the colors of this kind of chart yet.".into());
            }
            let mut changed = held.clone();
            crate::chart_styles::restyle(&mut changed, None, Some(*colors));
            replaced(host, sheet, part, changed)
        }
        ChartDesign::Data(entries) => replaced(host, sheet, part, with_series(host, sheet, held, entries)?),
        ChartDesign::Formula(ChartPiece::Series(place) | ChartPiece::Point { series: place, .. }, formula) => {
            replaced(host, sheet, part, with_series(host, sheet, held, &rewritten(held, *place, formula)?)?)
        }
        ChartDesign::Formula(piece @ (ChartPiece::Title | ChartPiece::AxisTitle(_)), text) => {
            if !text.trim_start().starts_with('=') {
                return design(host, sheet, held, &ChartDesign::Text(*piece, text.clone()));
            }
            let formula = chart::one_cell(host, sheet, text.trim())?;
            let shown = host.linked_title(sheet, Some(&formula)).unwrap_or_default();
            let formula = if held.made { formula } else { host.reference_in_file(held, &formula, sheet)? };
            if let ChartPiece::AxisTitle(id) = piece {
                return with_axis(*id, &|axis| (axis.title, axis.title_formula) = (Some(shown.clone()), Some(formula.clone())));
            }
            replaced(host, sheet, part, Chart { title: Some(shown), title_formula: Some(formula), auto_title_deleted: false, ..held.clone() })
        }
        ChartDesign::Formula(..) => Err("Only a series and a title have a formula.".into()),
        // The title it shows already stays an automatic one.
        ChartDesign::Title(title) if title.is_some() && *title == host.shown_chart_title(sheet, held) => Ok(Vec::new()),
        ChartDesign::Title(title) => chart::prepare_properties(host, sheet, revision, part, title.clone(), true, None),
        ChartDesign::AxisTitle { vertical, title } if modern => {
            with_axis(axis(*vertical)?.id, &|axis| axis.title.clone_from(title))
        }
        ChartDesign::Axis { vertical, shown } if modern => with_axis(axis(*vertical)?.id, &|axis| axis.deleted = !shown),
        // The cell it shows already stays its text.
        ChartDesign::AxisTitle { vertical, title } if title.is_some() && *title == host.shown_axis_title(sheet, axis(*vertical)?) => Ok(Vec::new()),
        ChartDesign::AxisTitle { vertical, title } => {
            chart::prepare_axis_labels(host, sheet, revision, part, axis(*vertical)?.id, Some(title.clone()), None)
        }
        ChartDesign::Titles { title, horizontal, vertical } => {
            let edits = if *title == host.shown_chart_title(sheet, held) {
                Vec::new()
            } else {
                chart::prepare_properties(host, sheet, revision, part, title.clone(), true, None)?
            };
            let mut changed = match edits.into_iter().next() {
                Some(CellEdit::Charts { charts, .. }) => charts.into_iter().find(|chart| chart.part == part)
                    .ok_or("The chart no longer exists.")?,
                _ => held.clone(),
            };
            for (upright, title) in [(false, horizontal), (true, vertical)] {
                let id = primary_axis(held, upright).map(|axis| axis.id);
                if id.is_none() && title.is_some() {
                    axis(upright)?;
                }
                for axis in changed.axes.iter_mut().filter(|axis| Some(axis.id) == id) {
                    if *title != host.shown_axis_title(sheet, axis) {
                        (axis.title, axis.title_formula) = (title.clone(), None);
                    }
                }
            }
            replaced(host, sheet, part, changed)
        }
        ChartDesign::Axis { vertical, shown } => {
            chart::prepare_axis_visible(host, sheet, revision, part, axis(*vertical)?.id, *shown, None)
        }
        ChartDesign::Markers(shown) => {
            let mut changed = held.clone();
            for plot in changed.plots.iter_mut().filter(|plot| plot.kind == "lineChart") {
                plot.markers |= *shown;
                for series in &mut plot.series {
                    let none = series.marker.as_ref().is_some_and(|marker| marker.symbol.as_deref() == Some("none"));
                    if none && *shown {
                        series.marker = None;
                    } else if !none && !shown {
                        series.marker = Some(calc_doc_model::ChartMarker { symbol: Some("none".into()), ..Default::default() });
                    }
                }
            }
            replaced(host, sheet, part, changed)
        }
        ChartDesign::Gridlines { vertical, minor, shown } => {
            let id = axis(*vertical)?.id;
            let mut changed = held.clone();
            for axis in changed.axes.iter_mut().filter(|axis| axis.id == id) {
                let lines = if *minor { &mut axis.minor_gridlines } else { &mut axis.major_gridlines };
                if lines.is_some() != *shown {
                    // The style part of a chart of 2016 has the look of its gridlines.
                    *lines = shown.then(|| if modern { Default::default() } else { chart::gridline_look(*minor) });
                    if !*minor {
                        axis.major_gridline_color = None;
                    }
                }
            }
            replaced(host, sheet, part, changed)
        }
        ChartDesign::Lines { drop, high_low } => {
            let mut changed = held.clone();
            let wanted = |[can_drop, can_span, _]: [bool; 3]| (!drop || can_drop) && (!high_low || can_span);
            if (*drop || *high_low) && !held.plots.iter().any(|plot| wanted(plot_lines(plot))) {
                return Err("This kind of chart has no such lines.".into());
            }
            for plot in changed.plots.iter_mut().filter(|plot| plot.kind != "stockChart" && wanted(plot_lines(plot))) {
                (plot.drop_lines, plot.high_low_lines) = (*drop, *high_low);
            }
            replaced(host, sheet, part, changed)
        }
        ChartDesign::UpDownBars(shown) => {
            let mut changed = held.clone();
            let mut found = false;
            for plot in changed.plots.iter_mut().filter(|plot| plot_lines(plot)[2] && (plot.series.len() > 1 || !shown)) {
                (plot.up_down_bars, found) = (*shown, true);
            }
            if *shown && !found {
                return Err("Up/down bars need a line chart with two series or more.".into());
            }
            replaced(host, sheet, part, changed)
        }
        ChartDesign::ErrorBars(amount) => {
            let mut changed = held.clone();
            if amount.is_some() && !held.plots.iter().any(|plot| series_lines(plot)[0]) {
                return Err("This kind of chart has no error bars.".into());
            }
            for plot in changed.plots.iter_mut().filter(|plot| series_lines(plot)[0]) {
                // Points have them both ways.
                let ways: &[Option<&str>] = if matches!(plot.kind.as_str(), "scatterChart" | "bubbleChart") { &[Some("x"), Some("y")] } else { &[None] };
                for series in &mut plot.series {
                    series.error_bars = amount.iter().flat_map(|(kind, value)| ways.iter().map(|way| ChartErrorBars {
                        direction: way.map(str::to_owned),
                        kind: Some("both".into()),
                        value_type: Some((*kind).to_owned()),
                        value: value.clone(),
                        ..Default::default()
                    })).collect();
                }
            }
            replaced(host, sheet, part, changed)
        }
        ChartDesign::NoTrendlines => {
            let mut changed = held.clone();
            changed.plots.iter_mut().flat_map(|plot| &mut plot.series).for_each(|series| series.trendlines.clear());
            replaced(host, sheet, part, changed)
        }
        ChartDesign::Trendline { series: place, line } => {
            let (at, own) = series_at(held, *place).ok_or("The series no longer exists.")?;
            let index = held.plots[at].series[own].index;
            if !series_lines(&held.plots[at])[1] {
                return Err("A trendline cannot be added to this kind of series.".into());
            }
            let points = count(host, sheet, held.plots[at].series[own].values.as_ref());
            check_trendline(line, points)?;
            let mut changed = held.clone();
            for series in changed.plots[at].series.iter_mut().filter(|series| series.index == index) {
                // It has the series' own color, which a file states.
                let color = series.fill.clone().filter(|fill| fill.bytes().all(|b| b.is_ascii_alphanumeric()))
                    .or_else(|| (index < 6).then(|| format!("accent{}", index + 1)));
                let paint = calc_doc_model::ChartPaint { line: color, width: Some(19_050), dash: Some("sysDot".into()), ..Default::default() };
                // In a chart a macro made, whose style paints nothing, nothing is stated (Excel 16.0.20729).
                let paint = if held.made { Default::default() } else { paint };
                series.trendlines.push(ChartTrendline { paint, ..line.clone() });
            }
            replaced(host, sheet, part, changed)
        }
        ChartDesign::TrendlineSettings { series: place, place: number, line } => {
            let (at, own) = series_at(held, *place).ok_or("The series no longer exists.")?;
            check_trendline(line, count(host, sheet, held.plots[at].series[own].values.as_ref()))?;
            let mut changed = held.clone();
            let was = changed.plots[at].series[own].trendlines.get_mut(*number).ok_or("The trendline no longer exists.")?;
            // The equation of a moving average is none, and only some kinds can be held to an intercept.
            let equation = line.kind != "movingAvg";
            *was = ChartTrendline {
                shows_equation: line.shows_equation && equation,
                shows_r_squared: line.shows_r_squared && equation,
                intercept: line.intercept.clone().filter(|_| matches!(line.kind.as_str(), "linear" | "exp" | "poly")),
                paint: was.paint.clone(),
                label_format: was.label_format.clone(),
                ..line.clone()
            };
            replaced(host, sheet, part, changed)
        }
        ChartDesign::ErrorBarSettings { series: place, horizontal, bars, amounts } => {
            let (at, own) = series_at(held, *place).ok_or("The series no longer exists.")?;
            let mut changed = held.clone();
            let points = count(host, sheet, held.plots[at].series[own].values.as_ref());
            let was = changed.plots[at].series[own].error_bars.iter_mut().find(|bars| (bars.direction.as_deref() == Some("x")) == *horizontal)
                .ok_or("The error bars no longer exist.")?;
            let mut now = ChartErrorBars { direction: was.direction.clone(), paint: was.paint.clone(), plus: None, minus: None, ..bars.clone() };
            if let Some(amounts) = amounts {
                now.value_type = Some("cust".into());
                now.value = None;
                for (at, (text, side)) in amounts.iter().zip(["plus", "minus"]).enumerate() {
                    let own = [&was.plus, &was.minus][at];
                    let needed = matches!(now.kind.as_deref(), Some(kind) if kind == "both" || kind == side);
                    let data = if text.trim() == chart::amounts_text(own.as_ref()) {
                        own.clone()
                    } else {
                        let data = chart::amounts_of_text(host, sheet, text.trim())?;
                        if data.is_some() && count(host, sheet, data.as_ref()) != points {
                            return Err(format!("Give one amount for each of the {points} values."));
                        }
                        data
                    };
                    if needed && data.is_none() {
                        return Err(format!("Give the amounts of the {side} side."));
                    }
                    *[&mut now.plus, &mut now.minus][at] = data;
                }
            } else if now.value_type.as_deref() == Some("stdErr") {
                now.value = None;
            } else if !now.value.as_ref().is_some_and(|value| value.parse::<f64>().is_ok_and(|value| value.is_finite() && value >= 0.)) {
                return Err("The amount must be a number that is not negative.".into());
            }
            *was = now;
            replaced(host, sheet, part, changed)
        }
        ChartDesign::Remove(ChartPiece::Title) => design(host, sheet, held, &ChartDesign::Title(None)),
        ChartDesign::Remove(ChartPiece::Legend) => design(host, sheet, held, &ChartDesign::Legend(None)),
        ChartDesign::Remove(ChartPiece::DataTable) => design(host, sheet, held, &ChartDesign::DataTable(None)),
        ChartDesign::Remove(ChartPiece::Axis(id)) if !modern => chart::prepare_axis_visible(host, sheet, revision, part, *id, false, None),
        ChartDesign::Remove(piece) => {
            let mut changed = held.clone();
            removed(&mut changed, *piece)?;
            replaced(host, sheet, part, changed)
        }
        ChartDesign::Text(ChartPiece::Title, text) => design(host, sheet, held, &ChartDesign::Title(Some(text.clone()).filter(|text| !text.is_empty()))),
        ChartDesign::Text(ChartPiece::AxisTitle(id), text) => {
            let axis = held.axes.iter().find(|axis| axis.id == *id).ok_or("The axis no longer exists.")?;
            if host.shown_axis_title(sheet, axis).as_ref() == Some(text) {
                return Ok(Vec::new());
            }
            if modern || text.is_empty() {
                return with_axis(*id, &|axis| (axis.title, axis.title_formula) = (Some(text.clone()).filter(|text| !text.is_empty()), None));
            }
            chart::prepare_axis_labels(host, sheet, revision, part, *id, Some(Some(text.clone())), None)
        }
        ChartDesign::Text(..) => Err("Only a title has a text of its own.".into()),
        ChartDesign::DataTable(keys) => {
            if !calc_doc_model::ChartDataTable::offered(&held.plots) {
                return Err("This kind of chart has no data table.".into());
            }
            let table = keys.map(|keys| match &held.data_table {
                Some(table) => calc_doc_model::ChartDataTable { keys, ..table.clone() },
                None => chart::data_table_look(keys),
            });
            replaced(host, sheet, part, Chart { data_table: table, ..held.clone() })
        }
        ChartDesign::Legend(None) => chart::prepare_properties(host, sheet, revision, part, None, false, Some(false)),
        // A legend that someone moved goes back to a side of the chart.
        ChartDesign::Legend(Some(place)) if held.element_place.contains_key("legend") => {
            let mut changed = held.clone();
            changed.legend = Some(place.clone());
            changed.element_place.remove("legend");
            replaced(host, sheet, part, changed)
        }
        ChartDesign::Legend(Some(place)) => chart::prepare_legend(host, sheet, revision, part, place),
        ChartDesign::Labels(shown) => {
            let mut changed = held.clone();
            // New labels look like the names on the axes, as the saver writes them.
            let axis_look = held.axes.iter().find_map(|axis| held.element_text.get(&format!("axis:{}", axis.id)));
            for plot in &mut changed.plots {
                let places = label_places(&plot.kind, plot.grouping.as_deref());
                // A plot can state labels for all its series, which a series then has to take back.
                let inherited = plot.show_values.is_some() || plot.labels.is_some();
                for series in &mut plot.series {
                    series.show_values = shown.as_ref().map(|_| false);
                    series.value_labels_source_linked = false;
                    series.labels = match shown {
                        None => inherited.then(|| ChartLabels { deleted: true, ..Default::default() }),
                        Some(place) => {
                            let mut labels = series.labels.take().filter(|labels| !labels.deleted)
                                .unwrap_or_else(|| {
                                    let mut labels = chart::plain_labels(&plot.kind);
                                    // Excel's pies have lines to the labels that are moved.
                                    labels.leaders = matches!(plot.kind.as_str(), "pieChart" | "doughnutChart" | "pie3DChart");
                                    if let Some(look) = axis_look {
                                        labels.text = look.clone();
                                    }
                                    labels
                                });
                            if !plot.kind.starts_with("cx:") {
                                labels.position = place.clone().filter(|at| places.contains(&at.as_str()));
                            }
                            Some(labels)
                        }
                    };
                }
            }
            replaced(host, sheet, part, changed)
        }
    }
}

/// The one chart of that name. Two of one name leave the change without a target.
pub(crate) fn named<'a>(host: &'a HostState, sheet: SheetId, name: &str) -> Option<&'a Chart> {
    let mut found = host.model().definitions().charts(sheet).iter().filter(|chart| chart.name == name);
    found.next().filter(|_| found.next().is_none())
}

/// What happens to selected drawing objects.
#[derive(Clone, Debug, PartialEq)]
pub enum ObjectsChange {
    /// The objects of these names go.
    Delete(Vec<String>),
    /// Each object's new left, top, width and height in points.
    Place(Vec<(String, [f64; 4])>),
}

fn one_object(host: &HostState, sheet: SheetId, name: &str, place: Option<[f64; 4]>) -> Result<Vec<CellEdit>, String> {
    let revision = host.revision().get();
    let definitions = host.model().definitions();
    if let Some(held) = named(host, sheet, name) {
        chart::prepare_properties(host, sheet, revision, &held.part, None, false, None)?;
        if let Some(place) = place {
            return chart::prepare_frame(host, sheet, revision, &held.part, None, Some(place.map(Points::new)));
        }
        if chart::is_chart_sheet(host, sheet) {
            return Err("Delete the chart sheet and not its chart.".into());
        }
        let charts: Vec<_> = definitions.charts(sheet).iter().filter(|chart| chart.part != held.part).cloned().collect();
        host.loaded().check_chart_set_on(sheet, &charts, false).map_err(|error| error.to_string())?;
        return Ok(vec![CellEdit::Charts { sheet, charts }]);
    }
    if definitions.controls(sheet).iter().any(|control| control.name == name) {
        return Err("A form control cannot be deleted, moved or resized yet (dc-sei2d).".into());
    }
    let id = crate::drawing_edit::shape_named(host, sheet, name)?.id;
    let change = match place.map(|place| place.map(|at| Some(Points::new(at)))) {
        None => ShapeChange::Delete { id },
        Some([left, top, width, height]) => ShapeChange::Place { id, left, top, width, height },
    };
    shapes::prepare(host, sheet, revision, change)
}

impl HostSession {
    /// Plan one change of the Chart Design tab to the chart `name`: no edits when the chart is so already.
    pub fn prepare_chart_design(&self, sheet: SheetId, name: &str, change: &ChartDesign) -> Result<Vec<CellEdit>, String> {
        let host = self.host();
        let held = named(host, sheet, name).ok_or("Select one chart.")?;
        design(host, sheet, held, change)
    }

    /// Plan the chart `chart`, with its formulas as they read now, in place of the one with its part, checked as the
    /// saver writes it.
    pub(crate) fn prepare_changed_chart(&self, sheet: SheetId, chart: Chart) -> Result<Vec<CellEdit>, String> {
        let host = self.host();
        chart::prepare_properties(host, sheet, host.revision().get(), &chart.part, None, false, None)?;
        let part = chart.part.clone();
        let held = host.model().definitions().charts(sheet).iter().find(|held| held.part == part).ok_or("The chart no longer exists.")?;
        replaced(host, sheet, &part, host.stored_chart(sheet, held, chart)?)
    }

    /// Plan a change to selected charts, pictures and shapes, all of them or none.
    pub fn prepare_objects(&self, sheet: SheetId, change: &ObjectsChange) -> Result<Vec<CellEdit>, String> {
        let steps: Vec<(&str, Option<[f64; 4]>)> = match change {
            ObjectsChange::Delete(names) => names.iter().map(|name| (name.as_str(), None)).collect(),
            ObjectsChange::Place(places) => places.iter().map(|(name, place)| (name.as_str(), Some(*place))).collect(),
        };
        self.prepare_steps(steps, |host, (name, place)| one_object(host, sheet, name, place))
    }

    /// Plans each step on what the ones before it leave: an edit of drawing objects holds the sheet's whole list.
    pub(crate) fn prepare_steps<T>(
        &self, steps: Vec<T>, plan: impl Fn(&HostState, T) -> Result<Vec<CellEdit>, String>,
    ) -> Result<Vec<CellEdit>, String> {
        let mut edits = Vec::new();
        let mut staged: Option<Self> = None;
        let mut left = steps.len();
        for step in steps {
            left -= 1;
            let session = staged.as_ref().unwrap_or(self);
            let step = plan(session.host(), step)?;
            if left > 0 && !step.is_empty() {
                let model = session.for_staged_edits(session.host().model().clone())
                    .preview_edits(&step).map_err(|error| error.to_string())?;
                staged = Some(session.for_staged_edits(model));
            }
            edits.extend(step);
        }
        Ok(edits)
    }
}

impl HostState {
    /// The cells the chart is drawn from and whether its series run along rows.
    pub fn chart_source(&self, sheet: SheetId, chart: &Chart) -> Option<(bool, GridArea)> {
        self.chart_source_of(sheet, chart)
    }
}
