//! The chart groups of a chart and what its series are drawn as (dc-3zb90): `Chart.ChartGroups` and its narrower
//! forms, `ChartGroup`, and of a series its type, its axes, its name, its formula and its deletion. A chart group is a plot
//! of the chart. A change is one of the chart, checked as the saver writes it ([`WorkbookAutomation::change_chart`]).

use super::chart_parts::one;
use super::report::{report, text_arg};
use super::*;
use crate::{ChartDesign, ChartSeriesSource, SeriesPlot, WorkbookCommand, on_secondary, plot_lines};
use InvokeKind::{Get, Method, Put};
use calc_doc_model::{Chart, ChartMarker, ChartPlot, ChartSeries};
use calc_object_model::{Handler, ReportItem};

pub(super) const OWNER: &str = "dc-3zb90";

/// The chart group kinds a property of a chart names, each with the plots it takes.
fn of_kind(plot: &ChartPlot, member: &str) -> bool {
    match member {
        "ColumnGroups" => plot.kind == "barChart" && plot.bar_direction.as_deref() != Some("bar"),
        "BarGroups" => plot.kind == "barChart" && plot.bar_direction.as_deref() == Some("bar"),
        "LineGroups" => plot.kind == "lineChart",
        "AreaGroups" => plot.kind == "areaChart",
        "PieGroups" => plot.kind == "pieChart",
        "DoughnutGroups" => plot.kind == "doughnutChart",
        "RadarGroups" => plot.kind == "radarChart",
        "XYGroups" => matches!(plot.kind.as_str(), "scatterChart" | "bubbleChart"),
        _ => false,
    }
}

const KINDS: [&str; 8] =
    ["ColumnGroups", "BarGroups", "LineGroups", "AreaGroups", "PieGroups", "DoughnutGroups", "RadarGroups", "XYGroups"];

/// `XlChartType` of the kinds a series of a combination can have: the plot, its grouping and whether it marks points.
const SERIES_TYPES: [(i64, &str, &str, bool); 12] = [
    (51, "barChart", "clustered", false),
    (52, "barChart", "stacked", false),
    (53, "barChart", "percentStacked", false),
    (4, "lineChart", "standard", false),
    (63, "lineChart", "stacked", false),
    (64, "lineChart", "percentStacked", false),
    (65, "lineChart", "standard", true),
    (66, "lineChart", "stacked", true),
    (67, "lineChart", "percentStacked", true),
    (1, "areaChart", "standard", false),
    (76, "areaChart", "stacked", false),
    (77, "areaChart", "percentStacked", false),
];

/// Whether a series of a line chart marks its points.
pub(super) fn marks(plot: &ChartPlot, series: &ChartSeries) -> bool {
    match &series.marker {
        Some(marker) => marker.symbol.as_deref() != Some("none"),
        None => plot.markers,
    }
}

fn apart(plot: &ChartPlot) -> bool {
    !plot.series.is_empty() && plot.series.iter().all(|series| series.exploded.iter().any(|(point, percent)| point.is_none() && *percent > 0))
}

/// The `XlChartType` of `series` in `plot`.
pub(super) fn plot_type(plot: &ChartPlot, marks: bool) -> Option<i32> {
    let grouping = plot.grouping.as_deref();
    let of = |plain, stacked, percent| match grouping {
        Some("percentStacked") => percent,
        Some("stacked") => stacked,
        _ => plain,
    };
    Some(match (plot.kind.as_str(), plot.bar_direction.as_deref()) {
        ("barChart", Some("bar")) => of(57, 58, 59),
        ("barChart", _) => of(51, 52, 53),
        ("lineChart", _) if marks => of(65, 66, 67),
        ("lineChart", _) => of(4, 63, 64),
        ("areaChart", _) => of(1, 76, 77),
        ("radarChart", _) => match plot.style.as_deref() {
            Some("marker") => 81,
            Some("filled") => 82,
            _ => -4151,
        },
        // Slices that all stand apart are a type of their own.
        ("pieChart", _) => if apart(plot) { 69 } else { 5 },
        ("doughnutChart", _) => if apart(plot) { 80 } else { -4120 },
        ("pie3DChart", _) => if apart(plot) { 70 } else { -4102 },
        ("bar3DChart", _) if grouping == Some("standard") => -4100,
        ("bar3DChart", Some("bar")) => of(60, 61, 62),
        ("bar3DChart", _) => of(54, 55, 56),
        ("line3DChart", _) => -4101,
        ("stockChart", _) => if plot.up_down_bars { 89 } else { 88 },
        ("area3DChart", _) => of(-4098, 78, 79),
        ("scatterChart", _) => match plot.series.first() {
            Some(series) if !crate::chart_styles::bare(series, true) => match (series.smooth, series.marker.as_ref().and_then(|marker| marker.symbol.as_deref()) != Some("none")) {
                (true, true) => 72,
                (true, false) => 73,
                (false, true) => 74,
                (false, false) => 75,
            },
            _ => -4169,
        },
        _ => return None,
    })
}

fn failed(call: &Call<'_>, class: &str) -> AutoError {
    let way = if matches!(call.member.invoke, Get) { "get" } else { "set" };
    AutoError::excel(1004, format!("Unable to {way} the {} property of the {class} class", call.member.name))
}

fn gone() -> AutoError {
    AutoError::excel(424, "Object required")
}

/// The series a macro holds by `key`, to change it.
pub(super) fn series_mut(chart: &mut Chart, key: u32) -> Result<&mut ChartSeries, AutoError> {
    let place = WorkbookAutomation::series_place(chart, key)?;
    chart.plots.iter_mut().flat_map(|plot| &mut plot.series).nth(place).ok_or_else(gone)
}

/// The parts of `=SERIES(name, categories, values, order)`, split at the commas outside quotes and brackets.
fn series_arguments(formula: &str) -> Option<Vec<String>> {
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
fn formula_source(text: &str, numbers: bool) -> Result<Option<ChartSeriesSource>, AutoError> {
    let bad = || AutoError::excel(1004, "Unable to set the Formula property of the Series class");
    if text.is_empty() {
        return Ok(None);
    }
    let Some(inner) = text.strip_prefix('{') else {
        return Ok(Some(ChartSeriesSource::Reference(text.to_owned())));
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
    Ok(Some(ChartSeriesSource::Literal(calc_doc_model::ChartData { cache, numeric: !words, ..Default::default() })))
}

impl WorkbookAutomation {
    pub(super) fn register_chart_groups(handlers: &mut Handlers<Self>) {
        let mut on = |interface: &str, member: &str, kind, handler: Handler<Self>| {
            handlers.on(interface, member, kind, handler);
        };
        on("Chart", "ChartGroups", Method, Self::chart_groups);
        for member in KINDS {
            on("Chart", member, Method, Self::chart_groups);
        }
        on("ChartGroups", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.group_places(t)?.len() as i32))
        });
        on("ChartGroups", "Item", Method, |m, t, c| m.group_item(t, one(c)?));

        // What a chart group says of its marks.
        on("ChartGroup", "Index", Get, |m, t, c| {
            no_args(c)?;
            let plot = Self::plot_of(t)?;
            let place = m.group_places(t)?.iter().position(|at| *at == plot).ok_or_else(gone)?;
            Ok(AutoValue::I4(place as i32 + 1))
        });
        on("ChartGroup", "SeriesCollection", Method, |m, t, c| {
            m.group_read(t, |_| ())?;
            let collection = object("SeriesCollection", t.key.clone());
            if c.arg(0).is_missing() { Ok(AutoValue::Object(collection)) } else { m.series_item(&collection, c) }
        });
        on("ChartGroup", "AxisGroup", Get, |m, t, c| {
            no_args(c)?;
            let place = Self::plot_of(t)?;
            m.real_chart(t, |chart| chart.plots.get(place as usize).map(|plot| AutoValue::I4(1 + i32::from(on_secondary(chart, plot)))))?.ok_or_else(gone)
        });
        on("ChartGroup", "AxisGroup", Put, |m, t, c| {
            let of: Vec<_> = m.group_read(t, |plot| plot.series.iter().map(|series| series.index).collect())?;
            m.put_axis_group(t, c, &of, "ChartGroup")
        });
        on("ChartGroup", "GapWidth", Get, |m, t, c| {
            // Lines, too, answer the width that columns have until it is set.
            m.group_number(t, c, |plot| Some(if plot.kind == "barChart" { plot.bar_gap as i32 } else { 150 }))
        });
        on("ChartGroup", "GapWidth", Put, |m, t, c| {
            m.put_group_number(t, c, 0..=500, |plot, value| (plot.kind == "barChart").then(|| plot.bar_gap = value as u32))
        });
        on("ChartGroup", "Overlap", Get, |m, t, c| m.group_number(t, c, |plot| Some(match plot.kind.as_str() {
            "barChart" => plot.bar_overlap,
            "pieChart" | "doughnutChart" => 0,
            _ => 100,
        })));
        on("ChartGroup", "Overlap", Put, |m, t, c| {
            m.put_group_number(t, c, -100..=100, |plot, value| (plot.kind == "barChart").then(|| plot.bar_overlap = value as i32))
        });
        on("ChartGroup", "DoughnutHoleSize", Get, |m, t, c| {
            m.group_number(t, c, |plot| Some(if plot.kind == "doughnutChart" { i32::from(plot.hole) } else { 0 }))
        });
        on("ChartGroup", "DoughnutHoleSize", Put, |m, t, c| {
            m.put_group_number(t, c, 10..=90, |plot, value| (plot.kind == "doughnutChart").then(|| plot.hole = value as u8))
        });
        on("ChartGroup", "FirstSliceAngle", Get, |m, t, c| {
            m.group_number(t, c, |plot| Some(i32::from(plot.first_slice)))
        });
        on("ChartGroup", "FirstSliceAngle", Put, |m, t, c| {
            m.put_group_number(t, c, 0..=360, |plot, value| {
                matches!(plot.kind.as_str(), "pieChart" | "doughnutChart").then(|| plot.first_slice = value as u16 % 360)
            })
        });
        on("ChartGroup", "BubbleScale", Get, |m, t, c| {
            m.group_number(t, c, |plot| Some(plot.bubble_scale.unwrap_or(100) as i32))
        });
        on("ChartGroup", "BubbleScale", Put, |m, t, c| {
            m.put_group_number(t, c, 0..=300, |plot, value| (plot.kind == "bubbleChart").then(|| plot.bubble_scale = Some(value as u32)))
        });
        on("ChartGroup", "SizeRepresents", Get, |m, t, c| {
            m.group_number(t, c, |plot| Some(1 + i32::from(plot.bubble_width)))
        });
        on("ChartGroup", "VaryByCategories", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::Bool(m.group_read(t, |plot| plot.vary_colors)?))
        });
        on("ChartGroup", "VaryByCategories", Put, |m, t, c| {
            let on = geometry::boolean(one(c)?)?;
            m.change_group(t, c, |plot| {
                plot.vary_colors = on;
                Some(())
            })
        });
        for member in ["HasDropLines", "HasHiLoLines", "HasUpDownBars"] {
            on("ChartGroup", member, Get, |m, t, c| {
                no_args(c)?;
                m.group_read(t, |plot| match c.member.name.as_str() {
                    "HasDropLines" => plot.drop_lines,
                    "HasHiLoLines" => plot.high_low_lines,
                    _ => plot.up_down_bars,
                }).map(AutoValue::Bool)
            });
            on("ChartGroup", member, Put, |m, t, c| {
                let on = geometry::boolean(one(c)?)?;
                m.put_group_lines(t, c, &c.member.name, on)
            });
        }
        for (member, has) in [("DropLines", "HasDropLines"), ("HiLoLines", "HasHiLoLines"), ("UpBars", "HasUpDownBars"), ("DownBars", "HasUpDownBars")] {
            on("ChartGroup", member, Get, |m, t, c| {
                no_args(c)?;
                let shown = m.group_read(t, |plot| match c.member.name.as_str() {
                    "DropLines" => plot.drop_lines,
                    "HiLoLines" => plot.high_low_lines,
                    _ => plot.up_down_bars,
                })?;
                if !shown {
                    return Err(failed(c, "ChartGroup"));
                }
                let class = ["DropLines", "HiLoLines", "UpBars", "DownBars"].into_iter().find(|class| *class == c.member.name).expect("a member above");
                Ok(AutoValue::Object(object(class, t.key.clone())))
            });
            on(member, "Delete", Method, match has {
                "HasDropLines" => |m, t, c| m.delete_group_lines(t, c, "HasDropLines"),
                "HasHiLoLines" => |m, t, c| m.delete_group_lines(t, c, "HasHiLoLines"),
                _ => |m, t, c| m.delete_group_lines(t, c, "HasUpDownBars"),
            });
        }

        // What a series is drawn as, and its place among the others.
        on("Series", "AxisGroup", Get, |m, t, c| {
            no_args(c)?;
            let (plot, _) = m.series_plot(t)?;
            m.real_chart(t, |chart| Ok(AutoValue::I4(1 + i32::from(on_secondary(chart, chart.plots.get(plot).ok_or_else(gone)?)))))?
        });
        on("Series", "AxisGroup", Put, |m, t, c| {
            let index = m.series_at(t)?.1.index;
            m.put_axis_group(t, c, &[index], "Series")
        });
        on("Series", "ChartType", Get, |m, t, c| {
            no_args(c)?;
            let (plot, series) = m.series_plot(t)?;
            m.real_chart(t, |chart| {
                let plot = &chart.plots[plot];
                plot_type(plot, marks(plot, &series))
            })?.map(AutoValue::I4).ok_or_else(|| AutoError::not_modelled("Series.ChartType of this kind of plot", OWNER))
        });
        on("Series", "ChartType", Put, Self::series_put_type);
        on("Series", "Name", Put, |m, t, c| {
            let name = m.plain_text(one(c)?)?;
            m.series_source(t, c, Some(name), None, None)
        });
        on("Series", "Formula", Put, |m, t, c| {
            let bad = || failed(c, "Series");
            let parts = series_arguments(&text_arg(one(c)?)?).filter(|parts| parts.len() == 4).ok_or_else(bad)?;
            let place = m.series_number(t, m.series_at(t)?.0)?;
            let number = if parts[3].is_empty() { place + 1 } else { parts[3].parse::<usize>().map_err(|_| bad())? };
            if number == 0 {
                return Err(bad());
            }
            let name = match parts[0].strip_prefix('"').and_then(|name| name.strip_suffix('"')) {
                Some(text) => text.replace("\"\"", "\""),
                None if parts[0].is_empty() => String::new(),
                None => format!("={}", parts[0]),
            };
            m.series_source(t, c, Some(name), formula_source(&parts[1], false)?, formula_source(&parts[2], true)?)?;
            if number == place + 1 { Ok(AutoValue::Empty) } else { m.series_renumber(t, c, number) }
        });
        for member in ["FormulaR1C1", "FormulaLocal", "FormulaR1C1Local"] {
            on("Series", member, Get, |m, t, c| {
                no_args(c)?;
                m.series_formula_in(t, c)?;
                let formula = m.invoke_named(t, "Formula", Get, &[])?;
                if !c.member.name.contains("R1C1") { Ok(formula) } else { m.series_notation(&text_arg(&formula)?, c, false).map(|text| AutoValue::text(&text)) }
            });
            on("Series", member, Put, |m, t, c| {
                m.series_formula_in(t, c)?;
                let mut formula = text_arg(one(c)?)?;
                if c.member.name.contains("R1C1") {
                    formula = m.series_notation(&formula, c, true)?;
                }
                m.invoke_named(t, "Formula", Put, &[AutoValue::text(&formula)])
            });
        }
        on("Series", "Delete", Method, Self::series_delete);
        on("SeriesCollection", "NewSeries", Method, |m, t, c| {
            no_args(c)?;
            // A series without data has one point, whose value is 1.
            let one = calc_doc_model::ChartData { cache: vec![Some("1".into())], numeric: true, ..Default::default() };
            m.add_series(t, c, None, None, ChartSeriesSource::Literal(one))
        });
        on("SeriesCollection", "Add", Method, Self::series_add);
    }

    /// A series formula in the language of the region: refused where that has other names or separators.
    fn series_formula_in(&self, target: &ObjectRef, call: &Call<'_>) -> Result<(), AutoError> {
        self.series_at(target)?;
        let profile = self.read_host(target, |session, _, _| Ok(session.host().entry_environment().profile))?;
        if call.member.name.ends_with("Local") && !super::formula::local_formula_syntax_is_invariant(profile) {
            return Err(AutoError::not_modelled(format!("{} for this language or separators", call.label()), OWNER));
        }
        Ok(())
    }

    /// `=SERIES(...)` with its references in the other notation; texts and array constants stay.
    fn series_notation(&self, formula: &str, call: &Call<'_>, to_a1: bool) -> Result<String, AutoError> {
        let bad = || failed(call, "Series");
        let parts = series_arguments(formula).ok_or_else(bad)?;
        let (from, to) = if to_a1 { (-4150, 1) } else { (1, -4150) };
        let mut written = Vec::with_capacity(parts.len());
        for (place, part) in parts.iter().enumerate() {
            if place == 3 || part.is_empty() || part.starts_with(['"', '{']) {
                written.push(part.clone());
                continue;
            }
            let args = [AutoValue::text(&format!("={part}")), AutoValue::I4(from), AutoValue::I4(to), AutoValue::I4(1)];
            let converted = text_arg(&self.invoke_named(&self.application(), "ConvertFormula", Method, &args).map_err(|_| bad())?).map_err(|_| bad())?;
            written.push(converted.trim_start_matches('=').to_owned());
        }
        Ok(format!("=SERIES({})", written.join(",")))
    }

    /// The zero-based plot a chart group, or a thing of one, denotes.
    pub(super) fn plot_of(target: &ObjectRef) -> Result<u32, AutoError> {
        match &target.key {
            ObjectKey::Report { item: ReportItem::ChartGroup(_, plot), .. } => Ok(*plot),
            _ => Err(geometry::type_mismatch()),
        }
    }

    /// The plots a `ChartGroups` holds: those with series, of the kind it was asked for.
    fn group_places(&self, target: &ObjectRef) -> Result<Vec<u32>, AutoError> {
        let kind = match &target.key {
            ObjectKey::Report { item: ReportItem::ChartGroups(_, kind), .. } => *kind,
            _ => None,
        };
        self.real_chart(target, |chart| {
            // A chart without any series still has the group that its first series joins.
            let empty = chart.plots.iter().all(|plot| plot.series.is_empty());
            chart.plots.iter().enumerate().filter(|(place, _)| !empty || *place == 0)
                .filter(|(_, plot)| (empty || !plot.series.is_empty()) && kind.is_none_or(|kind| of_kind(plot, kind)))
                .map(|(place, _)| place as u32).collect()
        })
    }

    fn chart_groups(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 1 {
            return Err(geometry::bad_count());
        }
        self.real_chart(target, |_| ())?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        let kind = KINDS.into_iter().find(|kind| *kind == call.member.name);
        let groups = object("ChartGroups", ObjectKey::Report {
            workbook, sheet, item: ReportItem::ChartGroups(Self::chart_token(target)?, kind),
        });
        if call.arg(0).is_missing() { Ok(AutoValue::Object(groups)) } else { self.group_item(&groups, call.arg(0)) }
    }

    fn group_item(&self, target: &ObjectRef, index: &AutoValue) -> Reply {
        let place = usize::try_from(geometry::integer(index)?).ok().and_then(|index| index.checked_sub(1))
            .and_then(|index| self.group_places(target).map(|places| places.get(index).copied()).transpose())
            .transpose()?
            .ok_or_else(|| AutoError::excel(1004, "Application-defined or object-defined error"))?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        Ok(report(workbook, sheet, "ChartGroup", ReportItem::ChartGroup(Self::chart_token(target)?, place)))
    }

    pub(super) fn group_read<T>(&self, target: &ObjectRef, read: impl Fn(&ChartPlot) -> T) -> Result<T, AutoError> {
        let place = Self::plot_of(target)?;
        self.real_chart(target, |chart| chart.plots.get(place as usize).map(&read))?.ok_or_else(gone)
    }

    /// A number the group has, or Excel's refusal where its kind has none.
    fn group_number(&self, target: &ObjectRef, call: &Call<'_>, read: impl Fn(&ChartPlot) -> Option<i32>) -> Reply {
        no_args(call)?;
        self.group_read(target, read)?.map(AutoValue::I4).ok_or_else(|| failed(call, "ChartGroup"))
    }

    pub(super) fn change_group(&self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&mut ChartPlot) -> Option<()>) -> Reply {
        let place = Self::plot_of(target)?;
        self.change_chart(target, call, |chart| {
            change(chart.plots.get_mut(place as usize).ok_or_else(gone)?).ok_or_else(|| failed(call, "ChartGroup"))
        })
    }

    fn put_group_number(
        &self, target: &ObjectRef, call: &Call<'_>, range: std::ops::RangeInclusive<i64>, put: impl Fn(&mut ChartPlot, i64) -> Option<()>,
    ) -> Reply {
        let value = geometry::integer(one(call)?)?;
        if !range.contains(&value) {
            return Err(failed(call, "ChartGroup"));
        }
        self.change_group(target, call, |plot| put(plot, value))
    }

    fn put_group_lines(&self, target: &ObjectRef, call: &Call<'_>, member: &str, on: bool) -> Reply {
        self.change_group(target, call, |plot| {
            let [drop, high_low, bars] = plot_lines(plot);
            let (can, shown) = match member {
                "HasDropLines" => (drop, &mut plot.drop_lines),
                "HasHiLoLines" => (high_low, &mut plot.high_low_lines),
                _ => (bars, &mut plot.up_down_bars),
            };
            if on && !can {
                return None;
            }
            *shown = on;
            Some(())
        })
    }

    fn delete_group_lines(&self, target: &ObjectRef, call: &Call<'_>, member: &str) -> Reply {
        no_args(call)?;
        self.put_group_lines(target, call, member, false)?;
        Ok(AutoValue::Bool(true))
    }

    /// The plot of the series an object denotes or belongs to, and the series.
    pub(super) fn series_plot(&self, target: &ObjectRef) -> Result<(usize, ChartSeries), AutoError> {
        let (place, series) = self.series_at(target)?;
        let (plot, _) = self.real_chart(target, |chart| Self::series_location(chart, place))??;
        Ok((plot, series))
    }

    /// Text, or the text of the cell an object gives.
    pub(super) fn plain_text(&self, value: &AutoValue) -> Result<String, AutoError> {
        match value {
            AutoValue::Object(cell) => text_arg(&self.invoke_named(cell, "Value", Get, &[])?),
            value => text_arg(value),
        }
    }

    /// What each series is drawn as, in the order of the series' numbers, with whether it marks its points. `None` for a
    /// chart that is not of upright columns, lines and areas.
    fn series_plots(&self, target: &ObjectRef) -> Result<Option<Vec<(u32, SeriesPlot, bool)>>, AutoError> {
        self.real_chart(target, |chart| {
            let mut found = Vec::new();
            for plot in &chart.plots {
                let kind = plot.kind.as_str();
                let grouping = plot.grouping.as_deref();
                let (_, kind, grouping, _) = SERIES_TYPES.iter()
                    .find(|(_, known, group, _)| *known == kind && Some(*group) == grouping)
                    .filter(|_| plot.bar_direction.as_deref() != Some("bar"))?;
                let look = SeriesPlot { plot: kind, grouping, secondary: on_secondary(chart, plot) };
                found.extend(plot.series.iter().map(|series| (series.index, look, marks(plot, series))));
            }
            found.sort_by_key(|(index, ..)| *index);
            Some(found)
        })
    }

    /// Draws the series numbered in `of` as `change` says. The others of the group they join take its grouping.
    fn redraw(
        &self, target: &ObjectRef, call: &Call<'_>, of: &[u32], change: impl Fn(&mut SeriesPlot, &mut bool),
    ) -> Reply {
        let mut plots = self.series_plots(target)?
            .ok_or_else(|| AutoError::not_modelled(format!("{} in this kind of chart", call.label()), OWNER))?;
        let before = plots.clone();
        for (index, look, marked) in &mut plots {
            if of.contains(index) {
                change(look, marked);
            }
        }
        let joined: Vec<_> = plots.iter().filter(|(index, ..)| of.contains(index)).map(|(_, look, _)| *look).collect();
        for (_, look, _) in &mut plots {
            if let Some(group) = joined.iter().find(|group| (group.plot, group.secondary) == (look.plot, look.secondary)) {
                look.grouping = group.grouping;
            }
        }
        if plots == before {
            return Ok(AutoValue::Empty);
        }
        self.design_chart(target, call, &[ChartDesign::Series(plots.iter().map(|(_, look, _)| *look).collect())])?;
        self.change_chart(target, call, |chart| {
            for plot in chart.plots.iter_mut().filter(|plot| plot.kind == "lineChart") {
                let marked = |series: &ChartSeries| plots.iter().any(|(index, _, marked)| *index == series.index && *marked);
                plot.markers = plot.series.iter().any(marked);
                for series in &mut plot.series {
                    let hidden = series.marker.as_ref().is_some_and(|marker| marker.symbol.as_deref() == Some("none"));
                    if !marked(series) {
                        series.marker = Some(ChartMarker { symbol: Some("none".into()), ..Default::default() });
                    } else if hidden {
                        series.marker = None;
                    }
                }
            }
            Ok(())
        })
    }

    fn put_axis_group(&self, target: &ObjectRef, call: &Call<'_>, of: &[u32], class: &str) -> Reply {
        let secondary = match geometry::integer(one(call)?)? {
            1 => false,
            2 => true,
            _ => return Err(failed(call, class)),
        };
        // Nothing to do: also in a chart whose series cannot move.
        if geometry::integer(&self.invoke_named(target, "AxisGroup", Get, &[])?)? == 1 + i64::from(secondary) {
            return Ok(AutoValue::Empty);
        }
        // Excel keeps no chart on its secondary axes alone: when the last series of the primary ones are to leave, all
        // stand on the primary axes afterwards. It says nothing.
        if secondary && let Some(plots) = self.series_plots(target)?
            && plots.iter().all(|(index, look, _)| of.contains(index) || look.secondary)
        {
            let moved: Vec<u32> = plots.iter().filter(|(_, look, _)| look.secondary).map(|(index, ..)| *index).collect();
            return if moved.is_empty() { Ok(AutoValue::Empty) } else { self.redraw(target, call, &moved, |look, _| look.secondary = false) };
        }
        self.redraw(target, call, of, |look, _| look.secondary = secondary)
    }

    fn series_put_type(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let value = geometry::integer(one(call)?)?;
        if !super::report_draw::is_xl_chart_type(value) {
            return Err(failed(call, "Series"));
        }
        let index = self.series_at(target)?.1.index;
        if self.real_chart(target, |chart| chart.plots.iter().map(|plot| plot.series.len()).sum::<usize>())? == 1 {
            let (workbook, sheet, _) = Self::report_key(target)?;
            let chart = object("Chart", ObjectKey::Report { workbook, sheet, item: ReportItem::Chart(Self::chart_token(target)?) });
            return self.invoke_named(&chart, "ChartType", Put, &call.args);
        }
        let (_, plot, grouping, marked) = SERIES_TYPES.iter().find(|(known, ..)| *known == value)
            .ok_or_else(|| AutoError::not_modelled(format!("Series.ChartType = {value}"), OWNER))?;
        self.redraw(target, call, &[index], |look, marks| {
            (look.plot, look.grouping, *marks) = (plot, grouping, *marked);
        })
    }

    /// The series' name, categories and values, through the command the chart pane uses.
    fn series_source(
        &self, target: &ObjectRef, call: &Call<'_>, name: Option<String>, categories: Option<ChartSeriesSource>, values: Option<ChartSeriesSource>,
    ) -> Reply {
        let (plot, series) = self.series_plot(target)?;
        let ((_, sheet, _), part) = (Self::report_key(target)?, Self::chart_token(target)?);
        self.command(call, |session| Ok(WorkbookCommand::ChartSeries {
            sheet,
            revision: session.host().revision().get(),
            part: part.clone(),
            plot: plot as u32,
            series: Some(series.index),
            name: name.clone(),
            categories: categories.clone(),
            values: values.clone(),
            remove: false,
        }))
    }

    /// `Series.Delete`. A plot whose last series goes, goes with it, and with it the axes only it used.
    fn series_delete(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let place = self.series_at(target)?.0;
        self.change_chart(target, call, |chart| {
            let (at, index) = Self::series_location(chart, place)?;
            let was_primary = !on_secondary(chart, &chart.plots[at]);
            chart.plots[at].series.remove(index);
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
            Ok(())
        })?;
        Ok(AutoValue::Bool(true))
    }

    /// Adds a series to the chart's first group and gives it.
    fn add_series(
        &self, target: &ObjectRef, call: &Call<'_>, name: Option<String>, categories: Option<ChartSeriesSource>, values: ChartSeriesSource,
    ) -> Reply {
        let ((workbook, sheet, _), part) = (Self::report_key(target)?, Self::chart_token(target)?);
        let indices = |chart: &Chart| chart.plots.iter().flat_map(|plot| &plot.series).map(|series| series.index).collect::<Vec<_>>();
        let (held, plot) = self.real_chart(target, |chart| (indices(chart), 0_usize))?;
        self.command(call, |session| Ok(WorkbookCommand::ChartSeries {
            sheet,
            revision: session.host().revision().get(),
            part: part.clone(),
            plot: plot as u32,
            series: None,
            name: name.clone(),
            categories: categories.clone(),
            values: Some(values.clone()),
            remove: false,
        }))?;
        let key = self.real_chart(target, |chart| {
            let place = indices(chart).iter().position(|index| !held.contains(index))?;
            Some(Self::series_key(chart, place))
        })?.ok_or_else(gone)?;
        Ok(report(workbook, sheet, "Series", ReportItem::Series(part, key)))
    }

    /// `SeriesCollection.Add(Source, Rowcol, SeriesLabels, CategoryLabels)`: a series for each column of the source, or
    /// for each row.
    fn series_add(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if !matches!(call.arg(0), AutoValue::Object(_)) {
            return Err(AutoError::not_modelled("SeriesCollection.Add of values that are not cells", OWNER));
        }
        let given = |at: usize| if call.arg(at).is_missing() { Ok(false) } else { geometry::boolean(call.arg(at)) };
        let rows = match call.arg(1) {
            value if value.is_missing() => false,
            value => match geometry::integer(value)? { 1 => true, 2 => false, _ => return Err(AutoError::excel(1004, "Parameter not valid")) },
        };
        let (named, categories) = (given(2)?, given(3)?);
        let (_, sheet, _) = Self::report_key(target)?;
        let range = self.source_range(target, call.arg(0), sheet)?;
        if range.area_count() != 1 {
            return Err(AutoError::excel(1004, "Parameter not valid"));
        }
        let area = range.areas()[0];
        let sheet_name = self.read_host(target, |session, _, _| {
            session.host().model().sheet_by_id(area.sheet()).map(|sheet| sheet.name().text().to_string_lossy()).ok_or_else(gone)
        })?;
        let ((top, left), (bottom, right)) = ((area.first().row(), area.first().column()), (area.last().row(), area.last().column()));
        let cells = |line: u32, first: u32, last: u32| {
            let spell = |along: u32| {
                let (row, column) = if rows { (line, along) } else { (along, line) };
                format!("${}${row}", calc_fml::reference::column_letters(column))
            };
            let quoted = sheet_name.replace('\'', "''");
            if first == last { format!("'{quoted}'!{}", spell(first)) } else { format!("'{quoted}'!{}:{}", spell(first), spell(last)) }
        };
        let (mut lines, along) = if rows { (top..=bottom, (left, right)) } else { (left..=right, (top, bottom)) };
        let start = along.0 + u32::from(named);
        if start > along.1 {
            return Err(AutoError::excel(1004, "Parameter not valid"));
        }
        let shared = categories.then(|| lines.next()).flatten().map(|line| ChartSeriesSource::Reference(cells(line, start, along.1)));
        // Without categories of its own a series takes those of the chart's first.
        let shared = match shared {
            Some(shared) => Some(shared),
            None => self.real_chart(target, |chart| {
                let first = *chart.series_order().first()?;
                let held = chart.plots.iter().flat_map(|plot| &plot.series).nth(first)?;
                held.categories.as_ref()?.formula.clone().map(ChartSeriesSource::Reference)
            })?,
        };
        let mut last = AutoValue::Empty;
        for line in lines {
            let name = named.then(|| format!("={}", cells(line, along.0, along.0)));
            last = self.add_series(target, call, name, shared.clone(), ChartSeriesSource::Reference(cells(line, start, along.1)))?;
        }
        Ok(last)
    }
}

#[cfg(test)]
mod tests {
    use super::series_arguments;

    #[test]
    fn a_series_formula_is_split_outside_quotes_and_brackets() {
        let parts = |text| series_arguments(text).map(|parts| parts.join("|"));
        assert_eq!(parts("=SERIES(\"a,b\",'x,y'!$A$1:$A$2,{1,2},3)").as_deref(), Some("\"a,b\"|'x,y'!$A$1:$A$2|{1,2}|3"));
        assert_eq!(parts("=series(,,(S!A1,S!A2),1)").as_deref(), Some("||(S!A1,S!A2)|1"));
        assert_eq!(parts("=SUM(1)"), None);
        assert_eq!(parts("=SERIES(\"a,1)"), None);
    }
}
