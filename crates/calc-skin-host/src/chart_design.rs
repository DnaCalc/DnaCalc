//! The Chart Design tab: what it shows of a chart, and its changes as the host names them.

use calc_doc_model::{Chart, ChartAxis, ChartErrorBars, ChartPlot, ChartTrendline};
use calc_host::value::SheetId;
use calc_host::{Automatic, ShownColor, ChartDesign, ChartPiece, HostState, PartLook, SeriesEntry, SeriesPlot, label_places, on_secondary, plot_lines, primary_axis, series_lines, series_texts, sizes_text};
use calc_skin::grid::Area;
use calc_skin::{ChartPartLook, LineDash, PartColor, ChartErrorBarsFormat, ChartTrendlineFormat, ErrorBarAmount, ErrorBarSides, ChartLabelsFormat, ChartMarkerFormat, ChartSeriesFormat, AxisLabels, AxisMarks, ChartAxisFormat, ChartAxisFacts, ChartAxisName, ChartPart, ChartChoice, ChartEdit, ChartFacts, ChartFont, ChartLines, ChartLook, ChartSide, ChartSeriesFacts, ChartSeriesTexts, DataTableFacts, ErrorBarFacts, ErrorBars, LabelPlace, LegendPlace, Refusal, SeriesKind, SeriesLook, TextLook, TrendlineKind};

const LEGENDS: [(LegendPlace, &str); 5] = [
    (LegendPlace::Right, "r"),
    (LegendPlace::Top, "t"),
    (LegendPlace::Left, "l"),
    (LegendPlace::Bottom, "b"),
    (LegendPlace::TopRight, "tr"),
];

const LABELS: [(LabelPlace, &str); 9] = [
    (LabelPlace::Center, "ctr"),
    (LabelPlace::InsideEnd, "inEnd"),
    (LabelPlace::InsideBase, "inBase"),
    (LabelPlace::OutsideEnd, "outEnd"),
    (LabelPlace::BestFit, "bestFit"),
    (LabelPlace::Left, "l"),
    (LabelPlace::Right, "r"),
    (LabelPlace::Above, "t"),
    (LabelPlace::Below, "b"),
];

/// The name Insert > Charts gives a kind, which the host reads too.
pub(crate) fn kind_name(chart: ChartChoice) -> String {
    serde_json::to_value(chart).ok().and_then(|name| name.as_str().map(str::to_owned)).expect("a chart choice is a name")
}

/// The kinds of a combination's series, by the plot that draws each.
const SERIES: [(SeriesKind, &str, &str); 9] = [
    (SeriesKind::Column, "barChart", "clustered"),
    (SeriesKind::ColumnStacked, "barChart", "stacked"),
    (SeriesKind::ColumnPercent, "barChart", "percentStacked"),
    (SeriesKind::Line, "lineChart", "standard"),
    (SeriesKind::LineStacked, "lineChart", "stacked"),
    (SeriesKind::LinePercent, "lineChart", "percentStacked"),
    (SeriesKind::Area, "areaChart", "standard"),
    (SeriesKind::AreaStacked, "areaChart", "stacked"),
    (SeriesKind::AreaPercent, "areaChart", "percentStacked"),
];

/// The kinds of error bars the ribbon offers, each with the amount Excel gives it.
const ERROR_BARS: [(ErrorBars, &str, Option<&str>); 3] = [
    (ErrorBars::StandardError, "stdErr", None),
    (ErrorBars::Percentage, "percentage", Some("5")),
    (ErrorBars::StandardDeviation, "stdDev", Some("1")),
];

/// The lines a chart can have beside none, those it has, whether it has up/down bars, and its error bars.
fn elements(chart: &Chart) -> (Vec<ChartLines>, Option<ChartLines>, Option<bool>, Option<ErrorBarFacts>) {
    let can = chart.plots.iter().map(plot_lines).fold([false; 3], |all, plot| std::array::from_fn(|at| all[at] || plot[at]));
    let choices = [(can[0], ChartLines::Drop), (can[1], ChartLines::HighLow)].into_iter().filter(|(can, _)| *can).map(|(_, line)| line).collect();
    let has = |of: fn(&ChartPlot) -> bool| chart.plots.iter().filter(|plot| plot.kind != "stockChart").any(of);
    let lines = can[0].then(|| match (has(|plot| plot.drop_lines), has(|plot| plot.high_low_lines)) {
        (false, false) => Some(ChartLines::None),
        (true, false) => Some(ChartLines::Drop),
        (false, true) => Some(ChartLines::HighLow),
        (true, true) => None,
    }).flatten();
    let paired = chart.plots.iter().any(|plot| plot_lines(plot)[2] && plot.series.len() > 1);
    let mut kinds = chart.plots.iter().filter(|plot| series_lines(plot)[0]).flat_map(|plot| &plot.series).map(|series| {
        let kind = |bars: &ChartErrorBars| ERROR_BARS.iter().find(|(_, kind, amount)| {
            bars.kind.as_deref() == Some("both") && bars.value_type.as_deref() == Some(*kind) && bars.value.as_deref() == *amount
        }).map_or(ErrorBarFacts::Other, |(own, ..)| ErrorBarFacts::All(*own));
        let mut all = series.error_bars.iter().map(kind);
        let first = all.next().unwrap_or(ErrorBarFacts::None);
        if all.all(|next| next == first) { first } else { ErrorBarFacts::Other }
    });
    let bars = kinds.next().map(|first| if kinds.all(|next| next == first) { first } else { ErrorBarFacts::Other });
    (choices, lines, paired.then(|| has(|plot| plot.up_down_bars)), bars)
}

/// The series in their order, each by its shown name.
fn series(host: &HostState, sheet: SheetId, chart: &Chart, view: &calc_host::ChartView) -> Vec<ChartSeriesFacts> {
    // A series that a chart filter hides, or whose cells cannot be read, is not drawn.
    let drawn: Vec<_> = view.plots.iter().flat_map(|plot| &plot.series).collect();
    let hidden = || chart.plots.iter().flat_map(|plot| &plot.series).any(|series| series.filtered);
    let whole = hidden().then(|| {
        let mut whole = chart.clone();
        whole.plots.iter_mut().flat_map(|plot| &mut plot.series).for_each(|series| series.filtered = false);
        host.chart_drawn_as(sheet, &whole)
    }).flatten();
    let all: Vec<_> = whole.iter().flat_map(|whole| &whole.plots).flat_map(|plot| &plot.series).collect();
    let mut found: Vec<_> = chart.plots.iter().flat_map(|plot| {
        let look = (plot.bar_direction.as_deref() != Some("bar")).then(|| {
            let grouping = plot.grouping.as_deref().unwrap_or(if plot.kind == "barChart" { "clustered" } else { "standard" });
            SERIES.iter().find(|(_, kind, grouped)| *kind == plot.kind && *grouped == grouping)
        }).flatten().map(|(kind, ..)| SeriesLook { kind: *kind, secondary: on_secondary(chart, plot) });
        let (drawn, all) = (&drawn, &all);
        plot.series.iter().map(move |series| {
            let place = drawn.iter().position(|one| one.index == series.index);
            let shown = || all.iter().find(|one| one.index == series.index).map(|one| one.name.clone());
            let saved = || shown().or_else(|| series.name.as_ref().map(|name| name.cache.iter().flatten().cloned().collect::<Vec<_>>().join(" "))).unwrap_or_default();
            let name = place.map_or_else(saved, |place| drawn[place].name.clone());
            let trendlines = series_lines(plot)[1].then_some(series.trendlines.len() as u32);
            let (format, labels) = (series_format(plot, series).map(Box::new), labels_format(plot, series).map(Box::new));
            let lines = if trendlines.is_some() { series.trendlines.iter().map(trendline_format).collect() } else { Vec::new() };
            let (bars, across) = (error_bars_format(series, false), error_bars_format(series, true));
            (series, ChartSeriesFacts { name, look, trendlines, format, labels, trendline_formats: lines, error_bars: bars, horizontal_error_bars: across, drawn: place.map(|place| place as u32), ..Default::default() })
        })
    }).collect();
    found.sort_by_key(|(series, _)| series.order.unwrap_or(series.index));
    found.into_iter().enumerate().map(|(at, (held, facts))| {
        let (formula, cells) = host.chart_series_source(sheet, held, at + 1);
        let [name_cells, category_cells, value_cells] = cells.map(|area| area.map(Area::of));
        let [name, categories, values] = series_texts(held);
        let sizes = sizes_text(held);
        // The sizes of a bubble series stand at the end.
        let formula = match formula.strip_suffix(')') {
            Some(rest) if !sizes.is_empty() => format!("{rest},{sizes})"),
            _ => formula,
        };
        let texts = ChartSeriesTexts { name, categories, values, sizes };
        ChartSeriesFacts { formula, name_cells, category_cells, value_cells, texts, hidden: held.filtered, ..facts }
    }).collect()
}

fn piece(part: ChartPart) -> ChartPiece {
    match part {
        ChartPart::Title => ChartPiece::Title,
        ChartPart::Legend => ChartPiece::Legend,
        ChartPart::LegendEntry(entry) => ChartPiece::LegendEntry(entry),
        ChartPart::PlotArea => ChartPiece::PlotArea,
        ChartPart::DataTable => ChartPiece::DataTable,
        ChartPart::Axis(id) => ChartPiece::Axis(id),
        ChartPart::AxisTitle(id) => ChartPiece::AxisTitle(id),
        ChartPart::Gridlines { axis, minor } => ChartPiece::Gridlines { axis, minor },
        ChartPart::Series(series) => ChartPiece::Series(series as usize),
        ChartPart::Point { series, point } => ChartPiece::Point { series: series as usize, point },
        ChartPart::Labels(series) => ChartPiece::Labels(series as usize),
        ChartPart::Label { series, point } => ChartPiece::Label { series: series as usize, point },
        ChartPart::ErrorBars(series) => ChartPiece::ErrorBars(series as usize),
        ChartPart::Trendline { series, line } => ChartPiece::Trendline { series: series as usize, line: line as usize },
        ChartPart::DropLines => ChartPiece::DropLines,
        ChartPart::HighLowLines => ChartPiece::HighLowLines,
        ChartPart::UpDownBars => ChartPiece::UpDownBars,
    }
}

/// The part of a chart that [`calc_host::chart_looks`] names.
fn named(piece: ChartPiece) -> ChartPart {
    match piece {
        ChartPiece::Title => ChartPart::Title,
        ChartPiece::Legend => ChartPart::Legend,
        ChartPiece::LegendEntry(entry) => ChartPart::LegendEntry(entry),
        ChartPiece::PlotArea => ChartPart::PlotArea,
        ChartPiece::DataTable => ChartPart::DataTable,
        ChartPiece::Axis(id) => ChartPart::Axis(id),
        ChartPiece::AxisTitle(id) => ChartPart::AxisTitle(id),
        ChartPiece::Gridlines { axis, minor } => ChartPart::Gridlines { axis, minor },
        ChartPiece::Series(series) => ChartPart::Series(series as u32),
        ChartPiece::Point { series, point } => ChartPart::Point { series: series as u32, point },
        ChartPiece::Labels(series) => ChartPart::Labels(series as u32),
        ChartPiece::Label { series, point } => ChartPart::Label { series: series as u32, point },
        ChartPiece::ErrorBars(series) => ChartPart::ErrorBars(series as u32),
        ChartPiece::Trendline { series, line } => ChartPart::Trendline { series: series as u32, line: line as u32 },
        ChartPiece::DropLines => ChartPart::DropLines,
        ChartPiece::HighLowLines => ChartPart::HighLowLines,
        ChartPiece::UpDownBars => ChartPart::UpDownBars,
    }
}

/// The cell that a title shows, as the formula bar has it.
fn linked(formula: &Option<String>) -> Option<String> {
    formula.as_ref().map(|formula| format!("={formula}"))
}

/// The axes that are drawn, by the names Excel lists them with.
fn axes(host: &HostState, sheet: SheetId, chart: &Chart) -> Vec<ChartAxisName> {
    chart.axes.iter().filter(|axis| !axis.deleted).map(|axis| {
        let mut plots = chart.plots.iter().filter(|plot| plot.axis_ids.contains(&axis.id));
        let secondary = plots.next().is_some_and(|plot| on_secondary(chart, plot)) && plots.all(|plot| on_secondary(chart, plot));
        let way = if matches!(axis.position.as_deref(), Some("l" | "r")) { "Vertical" } else { "Horizontal" };
        let name = match axis.kind.as_str() {
            "serAx" => "Depth (Series) Axis".to_owned(),
            kind => format!("{}{way} ({}) Axis", if secondary { "Secondary " } else { "" }, if kind == "valAx" { "Value" } else { "Category" }),
        };
        ChartAxisName {
            id: axis.id,
            name,
            title: host.shown_axis_title(sheet, axis),
            title_formula: linked(&axis.title_formula),
            format: axis_format(host, sheet, chart, axis).map(Box::new),
            major_gridlines: axis.major_gridlines.is_some(),
            minor_gridlines: axis.minor_gridlines.is_some(),
        }
    }).collect()
}

fn series_format(plot: &calc_doc_model::ChartPlot, series: &calc_doc_model::ChartSeries) -> Option<ChartSeriesFormat> {
    let kind = plot.kind.as_str();
    let (bars, slices) = (kind == "barChart", matches!(kind, "pieChart" | "doughnutChart"));
    let shape = match &series.marker {
        Some(marker) => marker.symbol.clone().filter(|symbol| symbol != "auto").unwrap_or_else(|| "automatic".into()),
        None if plot.markers || kind == "scatterChart" => "automatic".into(),
        None => "none".into(),
    };
    let format = ChartSeriesFormat {
        gap: bars.then_some(plot.bar_gap),
        overlap: bars.then_some(plot.bar_overlap),
        hole: (kind == "doughnutChart").then_some(u32::from(plot.hole)),
        first_slice: slices.then_some(u32::from(plot.first_slice)),
        apart: slices.then(|| series.exploded.iter().find(|(point, _)| point.is_none()).map_or(0, |(_, percent)| *percent)),
        smooth: matches!(kind, "lineChart" | "scatterChart").then_some(series.smooth),
        marker: matches!(kind, "lineChart" | "scatterChart").then(|| ChartMarkerFormat { shape, size: series.marker.as_ref().and_then(|marker| marker.size) }),
    };
    (format != ChartSeriesFormat::default()).then_some(format)
}

/// How a file names the kind, with the order or the period.
fn trendline_kind(kind: TrendlineKind) -> (&'static str, Option<u32>, Option<u32>) {
    match kind {
        TrendlineKind::Exponential => ("exp", None, None),
        TrendlineKind::Linear => ("linear", None, None),
        TrendlineKind::Logarithmic => ("log", None, None),
        TrendlineKind::Polynomial(order) => ("poly", Some(order), None),
        TrendlineKind::Power => ("power", None, None),
        TrendlineKind::MovingAverage(period) => ("movingAvg", None, Some(period)),
    }
}

fn trendline_format(line: &ChartTrendline) -> ChartTrendlineFormat {
    let kind = match line.kind.as_str() {
        "exp" => TrendlineKind::Exponential,
        "log" => TrendlineKind::Logarithmic,
        "poly" => TrendlineKind::Polynomial(line.order.unwrap_or(2)),
        "power" => TrendlineKind::Power,
        "movingAvg" => TrendlineKind::MovingAverage(line.period.unwrap_or(2)),
        _ => TrendlineKind::Linear,
    };
    ChartTrendlineFormat {
        kind, forward: line.forward.clone(), backward: line.backward.clone(), intercept: line.intercept.clone(),
        equation: line.shows_equation, r_squared: line.shows_r_squared, name: line.name.clone(),
    }
}

/// The error bars of a series along its values, or its horizontal ones.
fn error_bars_format(series: &calc_doc_model::ChartSeries, horizontal: bool) -> Option<Box<ChartErrorBarsFormat>> {
    let bars = series.error_bars.iter().find(|bars| (bars.direction.as_deref() == Some("x")) == horizontal)?;
    let value = || bars.value.clone().unwrap_or_default();
    Some(Box::new(ChartErrorBarsFormat {
        sides: match bars.kind.as_deref() { Some("plus") => ErrorBarSides::Plus, Some("minus") => ErrorBarSides::Minus, _ => ErrorBarSides::Both },
        caps: bars.end_cap,
        amount: match bars.value_type.as_deref() {
            Some("percentage") => ErrorBarAmount::Percentage(value()),
            Some("stdDev") => ErrorBarAmount::StandardDeviation(value()),
            Some("stdErr") => ErrorBarAmount::StandardError,
            Some("cust") => ErrorBarAmount::Custom { plus: calc_host::amounts_text(bars.plus.as_ref()), minus: calc_host::amounts_text(bars.minus.as_ref()) },
            _ => ErrorBarAmount::Fixed(value()),
        },
    }))
}

fn labels_format(plot: &calc_doc_model::ChartPlot, series: &calc_doc_model::ChartSeries) -> Option<ChartLabelsFormat> {
    let place = |name: &String| LABELS.iter().find(|(_, own)| own == name).map(|(place, _)| *place);
    let labels = series.labels.as_ref().or(plot.labels.as_ref())?;
    (!labels.deleted && (labels.value || labels.category || labels.series || labels.percent)).then(|| ChartLabelsFormat {
        value: labels.value,
        category: labels.category,
        series: labels.series,
        percent: labels.percent,
        separator: labels.separator.clone().filter(|separator| separator != ", "),
        place: labels.position.as_ref().and_then(place).unwrap_or(LabelPlace::Automatic),
        number_format: labels.number_format.clone().filter(|(_, linked)| !linked).map(|(format, _)| format),
    })
}

/// The tick marks by the names a file has for them.
const MARKS: [(AxisMarks, &str); 4] = [(AxisMarks::None, "none"), (AxisMarks::Inside, "in"), (AxisMarks::Outside, "out"), (AxisMarks::Cross, "cross")];

fn axis_format(host: &HostState, sheet: SheetId, chart: &Chart, axis: &calc_doc_model::ChartAxis) -> Option<ChartAxisFormat> {
    let values = axis.kind == "valAx";
    if !values && !matches!(axis.kind.as_str(), "catAx" | "dateAx") {
        return None;
    }
    let mark = |mark: &Option<String>| MARKS.iter().find(|(_, name)| mark.as_deref() == Some(*name)).map(|(mark, _)| *mark).unwrap_or_default();
    // Fifteen digits, as cells show at most.
    let number = |value: f64| format!("{value:.14e}").parse::<f64>().unwrap_or(value).to_string();
    let scale = values.then(|| calc_host::chart::axis_scale(host, sheet, &chart.part, axis.id).ok()).flatten();
    Some(ChartAxisFormat {
        values,
        minimum: axis.minimum.clone().filter(|_| values),
        maximum: axis.maximum.clone().filter(|_| values),
        major: axis.major_unit.clone().filter(|_| values),
        minor: axis.minor_unit.clone().filter(|_| values),
        log_base: axis.log_base.clone(),
        reversed: axis.reversed,
        unit: axis.display_unit.clone(),
        major_marks: mark(&axis.major_tick),
        minor_marks: mark(&axis.minor_tick),
        labels: match axis.labels_at.as_deref() {
            _ if axis.tick_labels_hidden => AxisLabels::None,
            Some("low") => AxisLabels::Low,
            Some("high") => AxisLabels::High,
            _ => AxisLabels::Beside,
        },
        number_format: axis.number_format.clone(),
        label_every: axis.label_skip,
        drawn: scale.map(|scale| [scale.minimum, scale.maximum, scale.step].map(number)),
    })
}

/// A color as a chart holds it: `RRGGBB` or a name of the theme, then `+name=value` for each change of it.
fn token(color: &calc_doc_model::ShapeColour) -> String {
    use calc_doc_model::ShapeColour;
    match color {
        ShapeColour::Rgb(rgb) => format!("{rgb:06X}"),
        ShapeColour::Scheme(name) => name.clone(),
        ShapeColour::Modified(base, changes) => changes.iter().fold(token(base), |text, (name, value)| format!("{text}+{name}={value}")),
    }
}

/// One look of a part as the engine changes it.
fn part_look(look: &ChartLook) -> Result<PartLook, Refusal> {
    let shown = |wanted: &Option<calc_skin::FormatColor>| wanted.map(|wanted| crate::drawing_edit::color(wanted).map(|color| token(&color))).transpose();
    Ok(match look {
        ChartLook::Fill(wanted) => PartLook::Fill(shown(wanted)?),
        ChartLook::Blend(blend) => {
            let made = crate::drawing_edit::blend(blend)?;
            PartLook::Blend(calc_doc_model::ChartGradient {
                stops: made.stops.iter().map(|(at, color)| (*at as u32, Some(token(color)))).collect(),
                angle: made.angle.map(|angle| angle as i32),
                path: made.path.is_some(),
                focus: made.focus.map(|sides| sides.map(|side| side as u32)).filter(|sides| *sides != [50_000; 4]),
                pattern: None,
            })
        }
        ChartLook::Outline(wanted) => PartLook::Line(shown(wanted)?),
        // A quarter of a point is 3175 EMU.
        ChartLook::OutlineWidth(quarters) => PartLook::Width(u32::from(*quarters) * 3_175),
        ChartLook::OutlineDash(dash) => PartLook::Dash(crate::drawing_edit::dash_name(*dash).into()),
        ChartLook::Shadow(place) => PartLook::Shadow(place.map(crate::drawing_edit::shadow)),
        ChartLook::FillAutomatic => PartLook::Automatic(Automatic::Fill),
        ChartLook::OutlineAutomatic => PartLook::Automatic(Automatic::Line),
        ChartLook::OutlineWidthAutomatic => PartLook::Automatic(Automatic::Width),
        ChartLook::Font(font) => {
            if font.underline == Some(true) || font.across.is_some() || font.down.is_some() {
                return Err(Refusal::NotModelled { owner: "dc-zjsg.6".into(), what: "Underlining or aligning the texts of a chart".into() });
            }
            PartLook::Font(calc_host::FontChange {
                family: font.face.clone(),
                size: font.size.as_deref().map(crate::drawing_edit::hundredths).transpose()?,
                bold: font.bold,
                italic: font.italic,
                color: font.color.map(crate::drawing_edit::letters).transpose()?.map(|color| color.map(|color| token(&color))),
            })
        }
    })
}

pub(crate) fn change(edit: &ChartEdit) -> Result<ChartDesign, Refusal> {
    let vertical = |axis: &ChartSide| *axis == ChartSide::Vertical;
    let title = |title: &Option<String>| title.clone().filter(|title| !title.is_empty());
    Ok(match edit {
        ChartEdit::Kind(kind) => ChartDesign::Kind(kind_name(*kind)),
        ChartEdit::SwitchRowColumn => ChartDesign::SwitchRowColumn,
        ChartEdit::Source(area) => ChartDesign::Source(crate::grid_area(*area)?),
        ChartEdit::Title(text) => ChartDesign::Title(title(text)),
        ChartEdit::AxisTitle { axis, title: text } => ChartDesign::AxisTitle { vertical: vertical(axis), title: title(text) },
        ChartEdit::Titles { title: text, horizontal, vertical } => {
            ChartDesign::Titles { title: title(text), horizontal: title(horizontal), vertical: title(vertical) }
        }
        ChartEdit::Axis { axis, shown } => ChartDesign::Axis { vertical: vertical(axis), shown: *shown },
        ChartEdit::Gridlines { axis, minor, shown } => {
            ChartDesign::Gridlines { vertical: vertical(axis), minor: *minor, shown: *shown }
        }
        ChartEdit::Legend(place) => ChartDesign::Legend(
            place.and_then(|place| LEGENDS.iter().find(|(own, _)| *own == place)).map(|(_, name)| (*name).to_owned()),
        ),
        ChartEdit::Labels(place) => ChartDesign::Labels(place.map(|place| {
            LABELS.iter().find(|(own, _)| *own == place).map(|(_, name)| (*name).to_owned())
        })),
        ChartEdit::Series(looks) => ChartDesign::Series(looks.iter().map(|look| {
            let (_, plot, grouping) = SERIES.iter().find(|(kind, ..)| *kind == look.kind).expect("every kind is listed");
            SeriesPlot { plot, grouping, secondary: look.secondary }
        }).collect()),
        ChartEdit::Lines(lines) => ChartDesign::Lines { drop: *lines == ChartLines::Drop, high_low: *lines == ChartLines::HighLow },
        ChartEdit::DataTable(keys) => ChartDesign::DataTable(*keys),
        ChartEdit::UpDownBars(shown) => ChartDesign::UpDownBars(*shown),
        ChartEdit::Formula { part, formula } => ChartDesign::Formula(piece(*part), formula.clone()),
        ChartEdit::Remove(part) => ChartDesign::Remove(piece(*part)),
        ChartEdit::Text { part, text } => ChartDesign::Text(piece(*part), text.clone()),
        ChartEdit::Look { part, look } => ChartDesign::Look(part.map(piece), part_look(look)?),
        ChartEdit::PartFormat { part, looks, legend } => ChartDesign::PartFormat {
            piece: part.map(piece),
            looks: looks.iter().map(part_look).collect::<Result<_, _>>()?,
            legend: legend.as_ref().and_then(|(place, over)| Some((LEGENDS.iter().find(|(own, _)| own == place)?.1.to_owned(), *over))),
        },
        ChartEdit::MatchStyle(part) => ChartDesign::MatchStyle(part.map(piece)),
        ChartEdit::MoveLabel { series, point, by } => ChartDesign::MoveLabel { series: *series as usize, point: *point, by: *by },
        ChartEdit::Place { part, place } => ChartDesign::Place(piece(*part), *place),
        ChartEdit::AxisFormat { axis, format } => {
            let mark = |own: AxisMarks| MARKS.iter().find(|(mark, _)| *mark == own).map(|(_, name)| (*name).to_owned());
            let format = (**format).clone();
            ChartDesign::AxisSettings(Box::new(calc_host::AxisSettings {
                axis: *axis,
                numbers: [format.minimum, format.maximum, format.major, format.minor],
                log_base: format.log_base,
                reversed: format.reversed,
                unit: format.unit,
                marks: [format.major_marks, format.minor_marks].map(mark),
                hidden: format.labels == AxisLabels::None,
                labels_at: match format.labels { AxisLabels::Low => Some("low".into()), AxisLabels::High => Some("high".into()), _ => None },
                number_format: format.number_format,
                label_every: format.label_every,
            }))
        }
        ChartEdit::SeriesFormat { series, format } => {
            let ChartSeriesFormat { gap, overlap, hole, first_slice, apart, smooth, marker } = (**format).clone();
            ChartDesign::SeriesSettings(*series as usize, Box::new(calc_host::SeriesSettings {
                gap, overlap, hole, first_slice, apart, smooth, marker: marker.map(|marker| (Some(marker.shape).filter(|shape| shape != "automatic"), marker.size)),
            }))
        }
        ChartEdit::LabelsFormat { series, format } => {
            let ChartLabelsFormat { value, category, series: name, percent, separator, place, number_format } = (**format).clone();
            ChartDesign::LabelSettings(series.map(|series| series as usize), Box::new(calc_doc_model::ChartLabels {
                value, category, series: name, percent, separator,
                position: LABELS.iter().find(|(own, _)| *own == place).map(|(_, name)| (*name).to_owned()),
                number_format: number_format.map(|format| (format, false)),
                ..Default::default()
            }))
        }
        ChartEdit::Axes(shown) => ChartDesign::Axes(*shown),
        ChartEdit::NoGridlines => ChartDesign::NoGridlines,
        ChartEdit::Layout(number) => ChartDesign::Layout(*number),
        ChartEdit::Style(style) => ChartDesign::Style(*style),
        ChartEdit::Colors(colors) => ChartDesign::Colors(*colors),
        ChartEdit::Data(entries) => ChartDesign::Data(entries.iter().map(|entry| {
            let ChartSeriesTexts { name, categories, values, sizes } = entry.texts.clone();
            SeriesEntry { was: entry.was.map(|was| was as usize), texts: [name, categories, values], sizes, shown: entry.shown }
        }).collect()),
        ChartEdit::ErrorBars(bars) => ChartDesign::ErrorBars(bars.and_then(|bars| {
            ERROR_BARS.iter().find(|(own, ..)| *own == bars).map(|(_, kind, amount)| (*kind, amount.map(str::to_owned)))
        })),
        ChartEdit::Trendline(None) => ChartDesign::NoTrendlines,
        ChartEdit::TrendlineFormat { series, line, format } => {
            let ChartTrendlineFormat { kind, forward, backward, intercept, equation, r_squared, name } = (**format).clone();
            let (kind, order, period) = trendline_kind(kind);
            ChartDesign::TrendlineSettings {
                series: *series as usize,
                place: *line as usize,
                line: ChartTrendline {
                    kind: kind.into(), order, period, forward, backward, intercept, shows_equation: equation, shows_r_squared: r_squared,
                    name: name.filter(|name| !name.is_empty()), ..Default::default()
                },
            }
        }
        ChartEdit::ErrorBarsFormat { series, horizontal, format } => {
            let ChartErrorBarsFormat { sides, caps, amount } = (**format).clone();
            let (value_type, value, amounts) = match amount {
                ErrorBarAmount::Fixed(value) => ("fixedVal", Some(value), None),
                ErrorBarAmount::Percentage(value) => ("percentage", Some(value), None),
                ErrorBarAmount::StandardDeviation(value) => ("stdDev", Some(value), None),
                ErrorBarAmount::StandardError => ("stdErr", None, None),
                ErrorBarAmount::Custom { plus, minus } => ("cust", None, Some([plus, minus])),
            };
            let kind = match sides { ErrorBarSides::Both => "both", ErrorBarSides::Plus => "plus", ErrorBarSides::Minus => "minus" };
            let bars = ChartErrorBars { kind: Some(kind.into()), value_type: Some(value_type.into()), value, end_cap: caps, ..Default::default() };
            ChartDesign::ErrorBarSettings { series: *series as usize, horizontal: *horizontal, bars, amounts }
        }
        ChartEdit::Trendline(Some(line)) => {
            let (kind, order, period) = trendline_kind(line.kind);
            ChartDesign::Trendline {
                series: line.series as usize,
                line: ChartTrendline {
                    kind: kind.into(),
                    order,
                    period,
                    forward: line.forward.clone(),
                    backward: line.backward.clone(),
                    intercept: line.intercept.clone(),
                    ..Default::default()
                },
            }
        }
    })
}

/// How the parts are drawn that Format Chart Element changes.
fn looks(chart: &Chart, view: &calc_host::ChartView) -> Vec<ChartPartLook> {
    let color = |color| match color {
        ShownColor::Automatic => PartColor::Automatic,
        ShownColor::None => PartColor::None,
        ShownColor::Solid(rgb) => crate::query::rgb_channels(&rgb).map_or(PartColor::Other, PartColor::Solid),
        ShownColor::Other => PartColor::Other,
    };
    calc_host::chart_looks(chart, view).into_iter().map(|(own, look)| ChartPartLook {
        part: own.map(named),
        fill: look.fill.map(color),
        line: color(look.line),
        // A point is 12700 EMU. Two places are what Excel shows.
        width: look.width.map(|width| ((f64::from(width) / 127.).round() / 100.).to_string()),
        dash: match look.dash.as_deref() {
            None => Some(LineDash::Solid),
            Some(name) => crate::drawing_edit::DASHES.into_iter().find(|dash| crate::drawing_edit::dash_name(*dash) == name),
        },
    }).collect()
}

/// The kind as Insert > Charts names it, or none where that does not offer it.
fn kind(chart: &Chart) -> Option<ChartChoice> {
    use ChartChoice as Of;
    let plot = match chart.plots.as_slice() {
        [plot] => plot,
        [bars, line] if bars.kind == "barChart" && line.kind == "lineChart" && line.series.len() == 1
            && bars.bar_direction.as_deref() == Some("col") && bars.grouping.as_deref() == Some("clustered") => return Some(Of::Combo),
        _ => return None,
    };
    let grouped = |[plain, stacked, percent]: [ChartChoice; 3]| match plot.grouping.as_deref() {
        Some("stacked") => stacked,
        Some("percentStacked") => percent,
        _ => plain,
    };
    Some(match (plot.kind.as_str(), plot.bar_direction.as_deref()) {
        ("barChart", Some("bar")) => grouped([Of::Bar, Of::BarStacked, Of::BarPercent]),
        ("barChart", _) => grouped([Of::Column, Of::ColumnStacked, Of::ColumnPercent]),
        ("lineChart", _) => grouped([Of::Line, Of::LineStacked, Of::LinePercent]),
        ("areaChart", _) => grouped([Of::Area, Of::AreaStacked, Of::AreaPercent]),
        ("pieChart", _) => Of::Pie,
        ("doughnutChart", _) => Of::Doughnut,
        ("scatterChart", _) => Of::Scatter,
        ("bubbleChart", _) => Of::Bubble,
        ("stockChart", _) => Of::Stock,
        ("radarChart", _) => match plot.style.as_deref() {
            Some("filled") => Of::RadarFilled,
            _ if plot.series.iter().all(|series| series.marker.as_ref().and_then(|marker| marker.symbol.as_deref()) == Some("none")) => Of::Radar,
            _ => Of::RadarMarkers,
        },
        ("cx:treemap", _) => Of::Treemap,
        ("cx:sunburst", _) => Of::Sunburst,
        ("cx:clusteredColumn", _) => if plot.pareto { Of::Pareto } else { Of::Histogram },
        ("cx:boxWhisker", _) => Of::BoxWhisker,
        ("cx:waterfall", _) => Of::Waterfall,
        ("cx:funnel", _) => Of::Funnel,
        _ => return None,
    })
}


/// How the texts of the chart look: its own, and those of the parts that have one.
fn fonts(host: &HostState, chart: &Chart, view: &calc_host::ChartView) -> Vec<ChartFont> {
    let mut parts = vec![None, Some(ChartPart::Title), Some(ChartPart::Legend), Some(ChartPart::DataTable)];
    for axis in chart.axes.iter().filter(|axis| !axis.deleted) {
        parts.extend([Some(ChartPart::Axis(axis.id)), Some(ChartPart::AxisTitle(axis.id))]);
    }
    let count = chart.plots.iter().map(|plot| plot.series.len()).sum::<usize>() as u32;
    parts.extend((0..count).map(|series| Some(ChartPart::Labels(series))));
    parts.into_iter().filter_map(|part| {
        let font = calc_host::chart_font(host, chart, view, part.map(piece))?;
        let look = TextLook {
            face: Some(font.family),
            size: Some((f64::from(font.size) / 100.0).to_string()),
            bold: Some(font.bold),
            italic: Some(font.italic),
            underline: Some(false),
            ..Default::default()
        };
        Some(ChartFont { part, look })
    }).collect()
}

pub(crate) fn facts(host: &HostState, sheet: SheetId, chart: &Chart, view: &calc_host::ChartView) -> ChartFacts {
    let place = |name: &str| LABELS.iter().find(|(_, own)| *own == name).map(|(place, _)| *place);
    let plot = chart.plots.first();
    let grouping = plot.and_then(|plot| plot.grouping.as_deref());
    let places = plot.map_or(&[][..], |plot| label_places(&plot.kind, grouping));
    let labels = plot.and_then(|plot| {
        let first = plot.series.first()?;
        let labels = first.labels.as_ref().or(plot.labels.as_ref());
        let shown = labels.map_or(first.show_values.or(plot.show_values) == Some(true), |labels| {
            !labels.deleted && (labels.value || labels.category || labels.series || labels.percent)
        });
        // Labels that name no place stand where the file format puts them for this kind.
        let own = match (plot.kind.as_str(), grouping) {
            ("barChart", Some("stacked" | "percentStacked")) => "ctr",
            ("barChart", _) => "outEnd",
            ("lineChart" | "scatterChart" | "bubbleChart" | "stockChart", _) => "r",
            ("pieChart", _) => "bestFit",
            _ => "",
        };
        let at = labels.and_then(|labels| labels.position.as_deref()).unwrap_or(own);
        shown.then(|| place(at).unwrap_or(LabelPlace::Automatic))
    });
    let source = host.chart_source(sheet, chart);
    let axis = |axis: &ChartAxis| ChartAxisFacts {
        shown: !axis.deleted,
        title: host.shown_axis_title(sheet, axis),
        major_gridlines: axis.major_gridlines.is_some(),
        minor_gridlines: axis.minor_gridlines.is_some(),
    };
    let (line_choices, lines, up_down_bars, error_bars) = elements(chart);
    ChartFacts {
        kind: kind(chart),
        title: host.shown_chart_title(sheet, chart),
        source: source.map(|(_, area)| Area::of(area)),
        by_rows: source.is_some_and(|(rows, _)| rows),
        horizontal: primary_axis(chart, false).map(&axis),
        vertical: primary_axis(chart, true).map(&axis),
        legend: chart.legend.as_deref().and_then(|at| LEGENDS.iter().find(|(_, own)| *own == at)).map(|(place, _)| *place),
        labels,
        label_places: places.iter().filter_map(|name| place(name)).collect(),
        series: series(host, sheet, chart, view),
        axes: axes(host, sheet, chart),
        title_formula: linked(&chart.title_formula),
        fonts: fonts(host, chart, view),
        looks: looks(chart, view),
        legend_over: chart.legend.is_some() && chart.looks.legend_over,
        line_choices,
        lines,
        up_down_bars,
        error_bars,
        data_table: calc_doc_model::ChartDataTable::offered(&chart.plots).then(|| match &chart.data_table {
            None => DataTableFacts::None,
            Some(table) if table.keys => DataTableFacts::LegendKeys,
            Some(_) => DataTableFacts::NoLegendKeys,
        }),
    }
}
