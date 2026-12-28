//! Settings of a chart, its groups, series and points that nothing here is drawn by (dc-3zb90): how a chart in space is
//! turned, what is protected, how a pie of pie is split, and what Excel answers to the members that this kind of chart
//! has no use for. The answers are those of Excel 16.0.20729 for 22 kinds of charts (`chart-part-questions.tsv`,
//! 26 December 2026).

use super::chart_groups::OWNER;
use super::chart_parts::one;
use super::ownership::class_name;
use super::report::{report, text_arg};
use super::report_draw::number;
use super::*;
use InvokeKind::{Get, Method, Put};
use calc_doc_model::{Chart, ChartLabels, ChartPlot};
use calc_object_model::{Handler, Paint, PaintLevel, ReportItem};

/// `Chart.Type` and `SubType`, the older pair in the place of `ChartType`.
fn old_type(plot: &ChartPlot) -> (i32, i32) {
    let level = plot.bar_direction.as_deref() == Some("bar");
    let subtype = match (plot.kind.as_str(), plot.grouping.as_deref()) {
        ("bar3DChart" | "line3DChart" | "area3DChart", Some("standard")) if plot.kind == "bar3DChart" => 4,
        (_, Some("stacked")) => 2,
        (_, Some("percentStacked")) => 3,
        ("bubbleChart", _) => 2,
        ("radarChart", _) if plot.style.as_deref() == Some("filled") => 2,
        ("ofPieChart", _) if plot.settings.get("ofPieType").is_some_and(|kind| kind == "bar") => 3,
        ("ofPieChart", _) => 2,
        ("surface3DChart", _) => if plot.wireframe { 2 } else { 1 },
        ("surfaceChart", _) => if plot.wireframe { 4 } else { 3 },
        _ => 1,
    };
    let kind = match plot.kind.as_str() {
        "barChart" if level => 2,
        "bar3DChart" if level => -4099,
        "bar3DChart" => -4100,
        "lineChart" => 4,
        "line3DChart" => -4101,
        "areaChart" => 1,
        "area3DChart" => -4098,
        "pieChart" | "ofPieChart" => 5,
        "pie3DChart" => -4102,
        "doughnutChart" => -4120,
        "scatterChart" | "bubbleChart" => -4169,
        "radarChart" => -4151,
        "surfaceChart" | "surface3DChart" => -4103,
        _ => 3,
    };
    (kind, subtype)
}

/// The shapes of pillars as the file names them, by the numbers of `XlBarShape`.
const PILLARS: [&str; 6] = ["box", "pyramid", "pyramidToMax", "cylinder", "cone", "coneToMax"];

/// The number of the shape that the pillars of a chart in space have.
fn pillars(chart: &Chart) -> Option<i32> {
    let plot = chart.plots.iter().find(|plot| plot.kind == "bar3DChart")?;
    let shape = plot.settings.get("shape").map_or("box", String::as_str);
    PILLARS.iter().position(|known| *known == shape).map(|at| at as i32)
}

fn round(plot: &ChartPlot) -> bool {
    matches!(plot.kind.as_str(), "pieChart" | "doughnutChart" | "ofPieChart" | "pie3DChart")
}

fn in_space(chart: &Chart) -> bool {
    chart.plots.iter().any(|plot| plot.kind.contains("3D") || plot.kind == "surfaceChart")
}

fn plain_failure() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

/// What Excel says of a member that this object does not have a value for.
fn no_value() -> AutoError {
    AutoError::excel(440, "Automation error")
}

/// A number of the chart that the file keeps under a name.
struct Kept {
    member: &'static str,
    setting: &'static str,
    standard: fn(&Chart) -> i32,
    range: std::ops::RangeInclusive<i64>,
    /// Only a chart in space takes another value.
    space: bool,
}

const KEPT: [Kept; 5] = [
    Kept { member: "Rotation", setting: "view3D/rotY", standard: |chart| if chart.plots.first().is_some_and(round) { 0 } else { 20 }, range: 0..=360, space: false },
    Kept {
        member: "Elevation", setting: "view3D/rotX",
        standard: |chart| if chart.plots.first().is_some_and(|plot| round(plot) && plot.kind != "pie3DChart") { 75 } else { 15 }, range: -90..=90, space: true,
    },
    // A surface seen from above has none.
    Kept { member: "Perspective", setting: "view3D/perspective", standard: |chart| if chart.plots.first().is_some_and(|plot| plot.kind == "surfaceChart") { 0 } else { 30 }, range: 0..=100, space: true },
    Kept { member: "HeightPercent", setting: "view3D/hPercent", standard: |_| 100, range: 5..=500, space: true },
    Kept { member: "DepthPercent", setting: "view3D/depthPercent", standard: |_| 100, range: 20..=2000, space: false },
];

fn kept(call: &Call<'_>) -> &'static Kept {
    KEPT.iter().find(|kept| kept.member == call.member.name).expect("a member of the list")
}

/// Yes or no of a chart: the member, its name in the file, and the answer without a word of it.
const SWITCHES: [(&str, &str, bool); 5] = [
    ("AutoScaling", "autoScaling", true),
    ("ShowDataLabelsOverMaximum", "showDLblsOverMax", false),
    ("ProtectData", "protection/data", false),
    ("ProtectFormatting", "protection/formatting", false),
    ("ProtectSelection", "protection/selection", false),
];

fn on(settings: &std::collections::BTreeMap<String, String>, name: &str, standard: bool) -> bool {
    settings.get(name).map_or(standard, |value| matches!(value.as_str(), "1" | "true"))
}

fn switch(on: bool) -> String {
    if on { "1".into() } else { "0".into() }
}

/// `XlChartSplitType` with the word of the file.
const SPLITS: [(i64, &str); 4] = [(1, "pos"), (2, "val"), (3, "percent"), (4, "cust")];

/// The answer of a member that says the same for every chart, group, series or point without an effect of the kind.
fn constant(class: &str, member: &str) -> Option<AutoValue> {
    Some(match (class, member) {
        ("Chart", "HasHiddenContent" | "HasPivotFields" | "ShowAllFieldButtons" | "ShowWindow" | "SizeWithWindow" | "ProtectGoalSeek") => AutoValue::Bool(false),
        ("Chart", "PrintedCommentPages" | "SeriesNameLevel") => AutoValue::I4(0),
        ("ChartGroup", "Has3DShading") => AutoValue::Bool(true),
        ("Series" | "Point" | "LegendKey", "Has3DEffect") => AutoValue::Bool(false),
        ("Series" | "Point" | "LegendKey", "PictureType") => AutoValue::I4(1),
        ("Series" | "Point" | "LegendKey", "PictureUnit" | "PictureUnit2") => AutoValue::R8(0.),
        ("Series", "BarShape") => AutoValue::I4(0),
        ("ChartObject", "Shadow") => AutoValue::Bool(false),
        _ => return None,
    })
}

impl WorkbookAutomation {
    pub(super) fn register_chart_settings(handlers: &mut Handlers<Self>) {
        let mut add = |interface: &str, member: &str, kind, handler: Handler<Self>| {
            handlers.on(interface, member, kind, handler);
        };

        // --- the older words for the kind of a chart ---------------------------------------------------
        for class in ["Chart", "ChartGroup", "Series"] {
            for member in ["Type", "SubType"] {
                if class == "Series" && member == "SubType" {
                    continue;
                }
                add(class, member, Get, |m, t, c| {
                    no_args(c)?;
                    let place = match class_name(t) {
                        "Series" => m.series_plot(t)?.0,
                        "ChartGroup" => Self::plot_of(t)? as usize,
                        _ => 0,
                    };
                    let (kind, subtype) = m.real_chart(t, |chart| chart.plots.get(place).map(old_type))?.ok_or_else(plain_failure)?;
                    Ok(AutoValue::I4(if c.member.name == "Type" { kind } else { subtype }))
                });
            }
        }

        // --- a chart in space --------------------------------------------------------------------------
        for held in &KEPT {
            add("Chart", held.member, Get, |m, t, c| {
                no_args(c)?;
                let held = kept(c);
                m.real_chart(t, |chart| {
                    let value = chart.settings.get(held.setting).and_then(|value| value.trim().trim_end_matches('%').parse().ok());
                    AutoValue::I4(value.unwrap_or_else(|| (held.standard)(chart)))
                })
            });
            add("Chart", held.member, Put, |m, t, c| {
                let (held, value) = (kept(c), geometry::integer(one(c)?)?);
                if held.space && !m.real_chart(t, in_space)? || !held.range.contains(&value) {
                    return Err(plain_failure());
                }
                m.put_setting(t, c, held.setting, value.to_string())
            });
        }
        add("Chart", "RightAngleAxes", Get, |m, t, c| {
            no_args(c)?;
            m.real_chart(t, |chart| AutoValue::Bool(on(&chart.settings, "view3D/rAngAx", false)))
        });
        add("Chart", "RightAngleAxes", Put, |m, t, c| {
            let value = geometry::boolean(one(c)?)?;
            if !m.real_chart(t, in_space)? {
                return Err(plain_failure());
            }
            m.put_setting(t, c, "view3D/rAngAx", switch(value))
        });
        add("Chart", "GapDepth", Get, |m, t, c| {
            no_args(c)?;
            m.real_chart(t, |chart| AutoValue::I4(chart.plots.first().and_then(|plot| plot.settings.get("gapDepth")?.parse().ok()).unwrap_or(150)))
        });
        add("Chart", "GapDepth", Put, |m, t, c| {
            let value = geometry::integer(one(c)?)?;
            let kind = m.real_chart(t, |chart| chart.plots.first().map(|plot| plot.kind.clone()).unwrap_or_default())?;
            match kind.as_str() {
                "bar3DChart" | "line3DChart" | "area3DChart" | "surface3DChart" if (0..=500).contains(&value) => m.change_chart(t, c, |chart| {
                    chart.plots[0].settings.insert("gapDepth".into(), value.to_string());
                    Ok(())
                }),
                "bar3DChart" | "line3DChart" | "area3DChart" | "surface3DChart" | "ofPieChart" | "bubbleChart" => Err(plain_failure()),
                // A flat chart takes it and stays as it is.
                _ => Ok(AutoValue::Empty),
            }
        });
        for (member, ..) in SWITCHES {
            add("Chart", member, Get, |m, t, c| {
                no_args(c)?;
                let (_, setting, standard) = SWITCHES.iter().find(|(member, ..)| *member == c.member.name).expect("a member of the list");
                m.real_chart(t, |chart| AutoValue::Bool(on(&chart.settings, setting, *standard)))
            });
            add("Chart", member, Put, |m, t, c| {
                let (_, setting, _) = SWITCHES.iter().find(|(member, ..)| *member == c.member.name).expect("a member of the list");
                m.put_setting(t, c, setting, switch(geometry::boolean(one(c)?)?))
            });
        }
        for (member, setting) in [("Enabled", "enabled"), ("ProtectChartObject", "protection/chartObject")] {
            add("ChartObject", member, Get, if setting == "enabled" {
                |m, t, c| { no_args(c)?; m.real_chart(t, |chart| AutoValue::Bool(on(&chart.settings, "enabled", true))) }
            } else {
                |m, t, c| { no_args(c)?; m.real_chart(t, |chart| AutoValue::Bool(on(&chart.settings, "protection/chartObject", false))) }
            });
            add("ChartObject", member, Put, if setting == "enabled" {
                // Excel 16.0.20729 takes it and stays with True.
                |m, t, c| { geometry::boolean(one(c)?)?; m.real_chart(t, |_| AutoValue::Empty) }
            } else {
                |m, t, c| m.put_setting(t, c, "protection/chartObject", switch(geometry::boolean(one(c)?)?))
            });
        }

        // --- what a chart on a worksheet says of a sheet, a window or a PivotTable ---------------------
        for (class, member) in [
            ("Chart", "HasHiddenContent"), ("Chart", "HasPivotFields"), ("Chart", "ShowAllFieldButtons"), ("Chart", "ShowWindow"), ("Chart", "SizeWithWindow"),
            ("Chart", "ProtectGoalSeek"), ("Chart", "PrintedCommentPages"), ("Chart", "SeriesNameLevel"), ("ChartGroup", "Has3DShading"),
            ("Series", "Has3DEffect"), ("Series", "PictureType"), ("Series", "PictureUnit"), ("Series", "PictureUnit2"), ("Series", "BarShape"),
            ("Point", "Has3DEffect"), ("Point", "PictureType"), ("Point", "PictureUnit"), ("Point", "PictureUnit2"), ("ChartObject", "Shadow"),
        ] {
            if !(class == "Point" && member == "PictureUnit") {
                add(class, member, Get, |m, t, c| {
                    no_args(c)?;
                    if let Some(shape) = m.real_chart(t, pillars)?.filter(|_| c.member.name == "BarShape") {
                        return Ok(AutoValue::I4(shape));
                    }
                    Ok(constant(class_name(t), &c.member.name).expect("a member of the list"))
                });
            }
            if matches!(member, "HasHiddenContent" | "HasPivotFields" | "PrintedCommentPages" | "PictureUnit" | "PictureUnit2" | "ShowAllFieldButtons") {
                continue;
            }
            add(class, member, Put, |m, t, c| {
                m.real_chart(t, |_| ())?;
                let (asked, held) = (one(c)?, constant(class_name(t), &c.member.name).expect("a member of the list"));
                let same = match held {
                    AutoValue::Bool(held) => geometry::boolean(asked)? == held,
                    _ => number(asked)? == number(&held)?,
                };
                match c.member.name.as_str() {
                    // Nothing holds a goal to seek in a chart any more, and a series without a picture has no way to draw it.
                    "ProtectGoalSeek" => Ok(AutoValue::Empty),
                    _ if same => Ok(AutoValue::Empty),
                    "PictureType" => Err(no_value()),
                    _ => Err(AutoError::not_modelled(c.label(), OWNER)),
                }
            });
        }
        for member in ["ShowAxisFieldButtons", "ShowLegendFieldButtons", "ShowReportFilterFieldButtons", "ShowValueFieldButtons"] {
            add("Chart", member, Get, |m, t, _| m.real_chart(t, |_| ()).and_then(|()| Err(plain_failure())));
        }
        for member in ["ProtectContents", "ProtectDrawingObjects", "ProtectionMode"] {
            add("Chart", member, Get, |m, t, c| {
                no_args(c)?;
                m.real_chart(t, |_| ())?;
                let (workbook, sheet, _) = Self::report_key(t)?;
                let own = m.with_target(t, |_, meta| Ok(AutoValue::Bool(meta.chart_sheets.contains(&sheet))))?;
                if !matches!(own, AutoValue::Bool(true)) {
                    return Err(plain_failure());
                }
                m.invoke_named(&object("Worksheet", ObjectKey::Worksheet { workbook, sheet }), &c.member.name, Get, &[])
            });
        }
        // The shape of the pillars of a chart in space, `XlBarShape`.
        add("Chart", "BarShape", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.real_chart(t, pillars)?.unwrap_or(0)))
        });
        add("Chart", "BarShape", Put, |m, t, c| {
            let shape = geometry::integer(one(c)?)?;
            let name = usize::try_from(shape).ok().and_then(|shape| PILLARS.get(shape)).ok_or_else(no_value)?;
            if m.real_chart(t, pillars)?.is_none() {
                return Err(plain_failure());
            }
            m.change_chart(t, c, |chart| {
                chart.plots.iter_mut().filter(|plot| plot.kind == "bar3DChart").for_each(|plot| drop(plot.settings.insert("shape".into(), (*name).into())));
                Ok(())
            })
        });
        add("Chart", "CategoryLabelLevel", Get, |m, t, c| {
            no_args(c)?;
            m.real_chart(t, |chart| AutoValue::I4(match chart.plots.first().map(|plot| plot.kind.as_str()) {
                Some("scatterChart" | "bubbleChart") => -3,
                _ => 0,
            }))
        });
        add("Chart", "PivotLayout", Get, |m, t, c| {
            no_args(c)?;
            m.real_chart(t, |_| AutoValue::Empty)
        });
        add("Chart", "DisplayValueNotAvailableAsBlank", Get, |m, t, c| {
            no_args(c)?;
            m.real_chart(t, |chart| AutoValue::Bool(chart.looks.na_as_blank))
        });
        add("Chart", "DisplayValueNotAvailableAsBlank", Put, |m, t, c| {
            let value = geometry::boolean(one(c)?)?;
            m.change_chart(t, c, |chart| {
                chart.looks.na_as_blank = value;
                Ok(())
            })
        });

        // --- chart groups ------------------------------------------------------------------------------
        add("ChartGroup", "SplitType", Get, |m, t, c| {
            no_args(c)?;
            let word = m.group_read(t, |plot| plot.settings.get("splitType").cloned())?;
            Ok(AutoValue::I4(SPLITS.iter().find(|(_, known)| Some(*known) == word.as_deref()).map_or(1, |(value, _)| *value as i32)))
        });
        add("ChartGroup", "SplitType", Put, |m, t, c| {
            let value = geometry::integer(one(c)?)?;
            let word = SPLITS.iter().find(|(known, _)| *known == value).ok_or_else(plain_failure)?.1;
            let points = m.second_points(t, Self::plot_of(t)? as usize)?;
            m.change_group(t, c, |plot| {
                if plot.settings.get("splitType").map_or("pos", String::as_str) == word {
                    return Some(());
                }
                // A new way to split begins anew: with the points that stand in the second plot now, by position or one
                // by one, and else below 1 or below 10 percent (Excel 16.0.20729).
                let start = match word {
                    "pos" => Some(points.len().to_string()),
                    "val" => Some("1".to_owned()),
                    "percent" => Some("10".to_owned()),
                    _ => None,
                };
                plot.settings.insert("splitType".into(), word.to_owned());
                match start {
                    Some(start) => {
                        plot.settings.insert("splitPos".into(), start);
                        plot.settings.remove("custSplit");
                    }
                    None => {
                        plot.settings.remove("splitPos");
                        plot.settings.insert("custSplit".into(), points.iter().map(usize::to_string).collect::<Vec<_>>().join(","));
                    }
                }
                Some(())
            })
        });
        add("ChartGroup", "SplitValue", Get, |m, t, c| {
            no_args(c)?;
            let (word, held) = m.group_read(t, |plot| Some((plot.settings.get("splitType").cloned(), plot.settings.get("splitPos").and_then(|value| value.parse().ok()))))?.unwrap_or_default();
            // Points chosen one by one have no such number.
            Ok(match (word.as_deref(), held) {
                (Some("cust"), _) => AutoValue::Empty,
                (_, Some(held)) => AutoValue::R8(held),
                _ => AutoValue::R8(m.second_points(t, Self::plot_of(t)? as usize)?.len() as f64),
            })
        });
        add("ChartGroup", "SplitValue", Put, |m, t, c| {
            let value = number(one(c)?)?;
            if !value.is_finite() {
                return Err(plain_failure());
            }
            m.put_group_setting(t, c, "splitPos", Some(value.to_string()))
        });
        add("ChartGroup", "SecondPlotSize", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.group_read(t, |plot| plot.settings.get("secondPieSize").and_then(|value| value.trim_end_matches('%').parse().ok()))?.unwrap_or(75)))
        });
        add("ChartGroup", "SecondPlotSize", Put, |m, t, c| {
            let value = geometry::integer(one(c)?)?;
            if !(5..=200).contains(&value) {
                return Err(AutoError::excel(5, "Invalid procedure call or argument"));
            }
            m.put_group_setting(t, c, "secondPieSize", Some(value.to_string()))
        });
        add("ChartGroup", "HasSeriesLines", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::Bool(m.group_read(t, |plot| plot.settings.contains_key("serLines"))?))
        });
        add("ChartGroup", "HasSeriesLines", Put, |m, t, c| {
            let value = geometry::boolean(one(c)?)?;
            m.put_group_lines(t, c, "HasSeriesLines", value)
        });
        add("ChartGroup", "SeriesLines", Get, |m, t, c| {
            no_args(c)?;
            let shown = m.group_read(t, |plot| plot.settings.contains_key("serLines") && (round(plot) || matches!(plot.grouping.as_deref(), Some("stacked" | "percentStacked"))))?;
            if !shown {
                return Err(no_value());
            }
            let (part, (workbook, sheet, _)) = (Self::chart_token(t)?, Self::report_key(t)?);
            let lines = calc_object_model::ChartElement::Group(calc_object_model::GroupPart::SeriesLines, Self::plot_of(t)?);
            Ok(report(workbook, sheet, "SeriesLines", ReportItem::ChartElement(part, lines, calc_object_model::ElementFace::Itself)))
        });
        // `chart_element_member` answers these.
        for (member, kind) in [("Name", Get), ("Border", Get), ("Format", Get), ("Select", Method), ("Delete", Method)] {
            add("SeriesLines", member, kind, |_, _, _| Err(geometry::type_mismatch()));
        }
        add("ChartGroup", "ShowNegativeBubbles", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::Bool(m.group_read(t, |plot| on(&plot.settings, "showNegBubbles", false))?))
        });
        add("ChartGroup", "ShowNegativeBubbles", Put, |m, t, c| {
            let value = geometry::boolean(one(c)?)?;
            m.put_group_setting(t, c, "showNegBubbles", Some(switch(value)))
        });
        // The names around a radar are the labels of its category axis.
        for (member, kind) in [("HasRadarAxisLabels", Get), ("HasRadarAxisLabels", Put), ("RadarAxisLabels", Get)] {
            add("ChartGroup", member, kind, |m, t, c| {
                if m.group_read(t, |plot| plot.kind != "radarChart")? {
                    return Err(no_value());
                }
                let chart = Self::chart_token(t)?;
                let (workbook, sheet, _) = Self::report_key(t)?;
                let axis = object("Axis", ObjectKey::Report { workbook, sheet, item: ReportItem::Axis(chart, 1) });
                match (c.member.name.as_str(), kind_of(c)) {
                    ("RadarAxisLabels", _) => m.invoke_named(&axis, "TickLabels", Get, &[]),
                    (_, Get) => {
                        let place = geometry::integer(&m.invoke_named(&axis, "TickLabelPosition", Get, &[])?)?;
                        Ok(AutoValue::Bool(place != -4142))
                    }
                    _ => {
                        let shown = geometry::boolean(one(c)?)?;
                        m.invoke_named(&axis, "TickLabelPosition", Put, &[AutoValue::I4(if shown { 4 } else { -4142 })])
                    }
                }
            });
        }
        for member in ["BinsType", "BinsCountValue", "BinWidthValue"] {
            add("ChartGroup", member, Get, |m, t, _| {
                m.group_read(t, |_| ())?;
                Err(AutoError::excel(445, "Object doesn't support this action"))
            });
        }

        // --- series and points -------------------------------------------------------------------------
        for class in ["Series", "Point"] {
            for member in ["ApplyPictToEnd", "ApplyPictToFront", "ApplyPictToSides"] {
                add(class, member, Get, |m, t, _| m.series_at(t).and_then(|_| Err(no_value())));
            }
        }
        add("Series", "InvertColor", Get, |m, t, c| {
            no_args(c)?;
            let color = m.series_at(t)?.1.invert_color.unwrap_or_else(|| "FFFFFF".into());
            m.chart_shows(t, &color)?.map(AutoValue::I4).ok_or_else(plain_failure)
        });
        add("Series", "InvertColorIndex", Get, |m, t, c| {
            no_args(c)?;
            let color = m.series_at(t)?.1.invert_color.unwrap_or_else(|| "FFFFFF".into());
            Ok(AutoValue::I4(super::chart_format::palette_index(&color)?))
        });
        for member in ["InvertColor", "InvertColorIndex"] {
            add("Series", member, Put, |m, t, c| {
                let value = geometry::integer(one(c)?)?;
                let color = if c.member.name == "InvertColor" {
                    let color = u32::try_from(value).ok().filter(|color| *color <= 0xFF_FF_FF).ok_or_else(plain_failure)?;
                    format!("{:02X}{:02X}{:02X}", color & 0xFF, (color >> 8) & 0xFF, color >> 16)
                } else {
                    let color = usize::try_from(value - 1).ok().and_then(|at| calc_func::DEFAULT_PALETTE.get(at)).ok_or_else(plain_failure)?;
                    color.trim_start_matches('#').to_ascii_uppercase()
                };
                let key = Self::held_series(t)?;
                m.change_chart(t, c, |chart| {
                    super::chart_groups::series_mut(chart, key)?.invert_color = Some(color.clone());
                    Ok(())
                })
            });
        }
        add("Series", "BubbleSizes", Get, |m, t, c| {
            no_args(c)?;
            let (plot, series) = m.series_plot(t)?;
            if !m.real_chart(t, |chart| chart.plots[plot].kind == "bubbleChart").unwrap_or(false) {
                return Err(AutoError::excel(5, "Invalid procedure call or argument"));
            }
            // A new series has none: Excel 16.0.20729 gives a text.
            let Some(sizes) = series.bubble_sizes else { return Ok(AutoValue::text("")) };
            Ok(AutoValue::text(&match sizes.formula {
                Some(formula) => format!("={formula}"),
                None => format!("{{{}}}", sizes.cache.iter().map(|value| value.clone().unwrap_or_default()).collect::<Vec<_>>().join(",")),
            }))
        });
        add("Series", "BubbleSizes", Put, |m, t, c| {
            let (plot, _) = m.series_plot(t)?;
            if m.real_chart(t, |chart| chart.plots[plot].kind != "bubbleChart")? {
                return Err(AutoError::excel(5, "Invalid procedure call or argument"));
            }
            let formula = m.cells_formula(one(c)?)?;
            let key = Self::held_series(t)?;
            m.change_chart(t, c, |chart| {
                super::chart_groups::series_mut(chart, key)?.bubble_sizes =
                    Some(calc_doc_model::ChartData { formula: Some(formula.clone()), cache: Vec::new(), numeric: true });
                Ok(())
            })
        });
        add("Point", "InvertIfNegative", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::Bool(m.series_at(t)?.1.invert))
        });
        add("Point", "InvertIfNegative", Put, |m, t, c| {
            let value = geometry::boolean(one(c)?)?;
            if m.series_at(t)?.1.invert == value { Ok(AutoValue::Empty) } else { Err(AutoError::not_modelled(c.label(), OWNER)) }
        });
        add("Point", "SecondaryPlot", Get, |m, t, c| {
            no_args(c)?;
            let (plot, _) = m.series_plot(t)?;
            match m.real_chart(t, |chart| chart.plots[plot].kind.clone())?.as_str() {
                "ofPieChart" => {
                    let point = Self::point_of(t).ok_or_else(plain_failure)? as usize;
                    let points = m.second_points(t, plot)?;
                    Ok(AutoValue::Bool(points.contains(&point)))
                }
                "pieChart" | "doughnutChart" | "pie3DChart" => Ok(AutoValue::Bool(false)),
                _ => Err(plain_failure()),
            }
        });
        add("Point", "SecondaryPlot", Put, |m, t, c| {
            let value = geometry::boolean(one(c)?)?;
            let (plot, _) = m.series_plot(t)?;
            match m.real_chart(t, |chart| chart.plots[plot].kind.clone())?.as_str() {
                "ofPieChart" => {
                    let point = Self::point_of(t).ok_or_else(plain_failure)? as usize;
                    let mut points = m.second_points(t, plot)?;
                    if points.contains(&point) == value {
                        return Ok(AutoValue::Empty);
                    }
                    points.retain(|held| *held != point);
                    if value {
                        points.push(point);
                        points.sort_unstable();
                    }
                    let points = points.iter().map(usize::to_string).collect::<Vec<_>>().join(",");
                    m.change_chart(t, c, |chart| {
                        chart.plots[plot].settings.insert("splitType".into(), "cust".into());
                        chart.plots[plot].settings.remove("splitPos");
                        chart.plots[plot].settings.insert("custSplit".into(), points.clone());
                        Ok(())
                    })
                }
                "pieChart" | "doughnutChart" | "pie3DChart" => Ok(AutoValue::Empty),
                _ => Err(plain_failure()),
            }
        });
        add("Point", "IsTotal", Get, |m, t, _| {
            m.series_at(t)?;
            Err(AutoError::excel(445, "Object doesn't support this action"))
        });
        add("Point", "Border", Get, |m, t, c| {
            no_args(c)?;
            let ObjectKey::Report { item: ReportItem::Point(_, key, point), .. } = &t.key else { return Err(geometry::type_mismatch()) };
            m.paint_child(t, Paint::Point(*key, *point), PaintLevel::Line, "Border")
        });
        add("Point", "ClearFormats", Method, |m, t, c| {
            no_args(c)?;
            let ObjectKey::Report { item: ReportItem::Point(_, key, point), .. } = t.key else { return Err(geometry::type_mismatch()) };
            m.change_chart(t, c, |chart| {
                let series = super::chart_groups::series_mut(chart, key)?;
                series.points.retain(|(at, _)| *at != point);
                series.point_markers.retain(|(at, _)| *at != point);
                series.exploded.retain(|(at, _)| *at != Some(point));
                Ok(())
            })
        });

        // --- selection ---------------------------------------------------------------------------------
        for class in ["Series", "Point", "DataLabels", "DataLabel", "LegendEntry", "DataTable", "Trendline", "ErrorBars"] {
            add(class, "Select", Method, Self::part_select);
        }
        add("LegendKey", "Select", Method, |m, t, c| m.part_select(&Self::keyed(t)?, c));

        // --- order among the drawings ------------------------------------------------------------------
        for member in ["BringToFront", "SendToBack"] {
            add("ChartObject", member, Method, |m, t, c| {
                no_args(c)?;
                m.real_chart(t, |_| ())?;
                m.order_chart(t, c)?;
                Ok(if c.member.name == "BringToFront" { AutoValue::Bool(true) } else { AutoValue::Empty })
            });
            add("ChartObjects", member, Method, |m, t, c| {
                no_args(c)?;
                let mut charts = m.every_chart(t)?;
                // They keep their order among each other.
                if c.member.name == "SendToBack" {
                    charts.reverse();
                }
                for chart in charts {
                    m.order_chart(&chart, c)?;
                }
                Ok(AutoValue::Empty)
            });
        }

        // --- labels ------------------------------------------------------------------------------------
        for class in ["DataLabels", "DataLabel"] {
            add(class, "Name", Get, |m, t, c| {
                no_args(c)?;
                let series = m.series_number(t, m.series_at(t)?.0)? + 1;
                Ok(AutoValue::text(&match &t.key {
                    ObjectKey::Report { item: ReportItem::DataLabel(_, _, point), .. } => format!("Text S{series}P{}", point + 1),
                    _ => format!("Text S{series}"),
                }))
            });
            add(class, "Type", Get, |m, t, c| {
                no_args(c)?;
                let labels = m.labels_shown(t)?;
                Ok(AutoValue::I4(labels.as_ref().map_or(-4142, label_type)))
            });
            add(class, "Orientation", Get, |m, t, c| {
                no_args(c)?;
                let turn = m.labels_shown(t)?.and_then(|labels| labels.turn);
                Ok(AutoValue::I4(match turn {
                    None | Some(0) => -4128,
                    Some(-5_400_000) => -4171,
                    Some(5_400_000) => -4170,
                    Some(turn) => -(f64::from(turn) / 60_000.).round() as i32,
                }))
            });
            add(class, "Orientation", Put, |m, t, c| {
                let turn = match geometry::integer(one(c)?)? {
                    -4128 => 0,
                    -4171 => -5_400_000,
                    -4170 => 5_400_000,
                    -4166 => return Err(AutoError::not_modelled(format!("{} = xlVertical", c.label()), OWNER)),
                    degrees @ -90..=90 => degrees as i32 * -60_000,
                    _ => return Err(no_value()),
                };
                m.labels_edit(t, c, |labels| {
                    labels.turn = Some(turn).filter(|turn| *turn != 0 || labels.turn.is_some());
                    labels.points.iter_mut().for_each(|(_, own)| own.turn = None);
                })
            });
            add(class, "ReadingOrder", Get, |m, t, c| {
                no_args(c)?;
                let said = m.labels_shown(t)?.and_then(|labels| labels.right_to_left);
                Ok(AutoValue::I4(match said { None => -5002, Some(false) => -5003, Some(true) => -5004 }))
            });
            add(class, "ReadingOrder", Put, |m, t, c| {
                let said = match geometry::integer(one(c)?)? {
                    -5002 => None,
                    -5003 => Some(false),
                    -5004 => Some(true),
                    _ => return Err(no_value()),
                };
                m.labels_edit(t, c, |labels| {
                    labels.right_to_left = said;
                    labels.points.iter_mut().for_each(|(_, own)| own.right_to_left = None);
                })
            });
        }
        add("DataLabels", "Type", Put, |m, t, c| {
            let value = geometry::integer(one(c)?)?;
            let (plot, _) = m.series_plot(t)?;
            if matches!(value, 3 | 5) && !m.real_chart(t, |chart| round(&chart.plots[plot]))? {
                return Err(AutoError::excel(5, "Invalid procedure call or argument"));
            }
            let (chart, (workbook, sheet, _)) = (Self::chart_token(t)?, Self::report_key(t)?);
            let series = object("Series", ObjectKey::Report { workbook, sheet, item: ReportItem::Series(chart, Self::held_series(t)?) });
            m.invoke_named(&series, "ApplyDataLabels", Method, &[AutoValue::I4(value as i32)])?;
            Ok(AutoValue::Empty)
        });
        add("DataLabel", "Type", Put, |m, t, c| {
            let value = geometry::integer(one(c)?)?;
            let (plot, _) = m.series_plot(t)?;
            if !matches!(value, -4142 | 2..=5) || matches!(value, 3 | 5) && !m.real_chart(t, |chart| round(&chart.plots[plot]))? {
                return Err(AutoError::excel(5, "Invalid procedure call or argument"));
            }
            m.labels_edit(t, c, |labels| {
                (labels.value, labels.category, labels.percent) = (value == 2, matches!(value, 4 | 5), matches!(value, 3 | 5));
                (labels.series, labels.cells, labels.bubble_size, labels.legend_key) = (false, false, false, false);
            })
        });
        add("DataLabels", "AutoText", Get, |m, t, c| {
            no_args(c)?;
            let labels = m.labels_shown(t)?;
            Ok(AutoValue::Bool(labels.is_none_or(|labels| labels.points.iter().all(|(_, label)| label.source.is_none()))))
        });
        add("DataLabels", "AutoText", Put, |m, t, c| {
            if !geometry::boolean(one(c)?)? {
                return Err(plain_failure());
            }
            m.labels_edit(t, c, |labels| labels.points.iter_mut().for_each(|(_, label)| label.source = None))
        });
        for member in ["Formula", "FormulaR1C1", "FormulaLocal", "FormulaR1C1Local"] {
            add("DataLabel", member, Get, |m, t, c| {
                no_args(c)?;
                let formula = m.labels_shown(t)?.and_then(|labels| labels.source).and_then(|source| source.formula);
                let Some(formula) = formula else { return m.invoke_named(t, "Text", Get, &[]) };
                let formula = AutoValue::text(&format!("={formula}"));
                if !c.member.name.contains("R1C1") {
                    return Ok(formula);
                }
                m.invoke_named(&m.application(), "ConvertFormula", Method, &[formula, AutoValue::I4(1), AutoValue::I4(-4150)])
            });
            add("DataLabel", member, Put, |m, t, c| {
                let text = text_arg(one(c)?)?;
                if !text.starts_with('=') {
                    return m.invoke_named(t, "Text", Put, &[AutoValue::text(&text)]);
                }
                let (formula, shown) = m.linked_cell(&text)?;
                m.labels_edit(t, c, |label| {
                    label.source = Some(calc_doc_model::ChartData { formula: Some(formula.clone()), cache: vec![Some(shown.clone())], numeric: false });
                })
            });
        }

        // --- the sample of a series in the legend ------------------------------------------------------
        add("LegendEntry", "LegendKey", Get, |m, t, c| {
            no_args(c)?;
            m.legend_key(t)
        });
        for member in [
            "Format", "Border", "Interior", "MarkerStyle", "MarkerSize", "MarkerBackgroundColor", "MarkerForegroundColor", "MarkerBackgroundColorIndex",
            "MarkerForegroundColorIndex", "Smooth", "InvertIfNegative", "Shadow", "PictureType", "PictureUnit2", "ClearFormats",
        ] {
            let kinds: &[InvokeKind] = match member {
                "Format" | "Border" | "Interior" => &[Get],
                "ClearFormats" => &[Method],
                _ => &[Get, Put],
            };
            for kind in kinds {
                add("LegendKey", member, *kind, |m, t, c| {
                    let answer = m.invoke_named(&Self::keyed(t)?, &c.member.name, c.member.invoke, &c.args);
                    // The key has a size also where the series has no markers (Excel 16.0.20729).
                    match answer {
                        Err(error) if c.member.name == "MarkerSize" && c.member.invoke == Get && !matches!(error, AutoError::NotModelled { .. }) => Ok(AutoValue::I4(5)),
                        answer => answer,
                    }
                });
            }
        }
        for class in ["LegendEntry", "DataTable", "Legend", "ChartTitle", "AxisTitle", "TickLabels", "ChartArea", "DataLabels", "DataLabel"] {
            add(class, "AutoScaleFont", Get, |m, t, c| {
                no_args(c)?;
                m.real_chart(t, |_| AutoValue::Bool(false))
            });
        }
    }

    /// The object whose sample a legend's key is.
    fn keyed(target: &ObjectRef) -> Result<ObjectRef, AutoError> {
        match &target.key {
            ObjectKey::Report { item: ReportItem::Series(..), .. } => Ok(object("Series", target.key.clone())),
            ObjectKey::Report { item: ReportItem::Point(..), .. } => Ok(object("Point", target.key.clone())),
            ObjectKey::Report { item: ReportItem::Trendline(..), .. } => Ok(object("Trendline", target.key.clone())),
            _ => Err(geometry::type_mismatch()),
        }
    }

    fn legend_key(&self, target: &ObjectRef) -> Reply {
        let number = Self::entry_number(target)?;
        let (part, (workbook, sheet, _)) = (Self::chart_token(target)?, Self::report_key(target)?);
        let by_points = self.legend_by_points(target)?;
        let item = self.real_chart(target, |chart| {
            let shown: Vec<_> = chart.plots.iter().flat_map(|plot| &plot.series).enumerate().filter(|(_, series)| !series.filtered).collect();
            if by_points {
                return shown.first().map(|(place, _)| ReportItem::Point(part.clone(), Self::series_key(chart, *place), number));
            }
            if let Some((place, _)) = shown.get(number as usize) {
                return Some(ReportItem::Series(part.clone(), Self::series_key(chart, *place)));
            }
            // The trendlines come after all series.
            let lines = shown.iter().flat_map(|(place, series)| (0..series.trendlines.len()).map(move |line| (*place, line)));
            lines.skip(number as usize - shown.len()).next().map(|(place, line)| ReportItem::Trendline(part.clone(), Self::series_key(chart, place), line as u32))
        })?;
        Ok(report(workbook, sheet, "LegendKey", item.ok_or_else(plain_failure)?))
    }

    /// The number of the entry in the legend that a key belongs to.
    pub(super) fn key_number(&self, target: &ObjectRef) -> Result<u32, AutoError> {
        let ObjectKey::Report { item, .. } = &target.key else { return Err(geometry::type_mismatch()) };
        if let ReportItem::Point(_, _, point) = item {
            return Ok(*point);
        }
        let (own, _) = self.series_at(target)?;
        let own = own as usize;
        self.real_chart(target, |chart| {
            let shown: Vec<_> = chart.plots.iter().flat_map(|plot| &plot.series).enumerate().filter(|(_, series)| !series.filtered).collect();
            let place = shown.iter().position(|(at, _)| *at == own)?;
            Some(match item {
                ReportItem::Trendline(_, _, line) => shown.len() + shown[..place].iter().map(|(_, series)| series.trendlines.len()).sum::<usize>() + *line as usize,
                _ => place,
            } as u32)
        })?.ok_or_else(plain_failure)
    }

    fn put_setting(&self, target: &ObjectRef, call: &Call<'_>, setting: &str, value: String) -> Reply {
        self.change_chart(target, call, |chart| {
            chart.settings.insert(setting.to_owned(), value.clone());
            Ok(())
        })
    }

    /// The points of a pie's series that stand in its second plot.
    pub(super) fn second_points(&self, target: &ObjectRef, plot: usize) -> Result<Vec<usize>, AutoError> {
        let part = Self::chart_token(target)?;
        self.read_host(target, |session, sheet, _| {
            let view = session.host().chart_view_by_part(sheet, &part, true).ok_or_else(|| AutoError::excel(424, "Object required"))?;
            Ok(view.plots.get(plot).and_then(|plot| plot.second.as_ref()).map(|second| second.points.clone()).unwrap_or_default())
        })
    }

    fn put_group_setting(&self, target: &ObjectRef, call: &Call<'_>, setting: &str, value: Option<String>) -> Reply {
        self.change_group(target, call, |plot| {
            match &value {
                Some(value) => plot.settings.insert(setting.to_owned(), value.clone()),
                None => plot.settings.remove(setting),
            };
            Some(())
        })
    }

    /// The chart before or behind the other drawings of its sheet.
    fn order_chart(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (part, (workbook, sheet, _)) = (Self::chart_token(target)?, Self::report_key(target)?);
        let shapes = object("Shapes", ObjectKey::Report { workbook, sheet, item: ReportItem::Shapes });
        let count = geometry::integer(&self.invoke_named(&shapes, "Count", Get, &[])?)?;
        let shape = object("Shape", ObjectKey::Report { workbook, sheet, item: ReportItem::ChartShape(part) });
        let place = geometry::integer(&self.invoke_named(&shape, "ZOrderPosition", Get, &[])?)?;
        let front = call.member.name == "BringToFront";
        if place == if front { count } else { 1 } {
            return Ok(AutoValue::Empty);
        }
        self.invoke_named(&shape, "ZOrder", Method, &[AutoValue::I4(i32::from(!front))])
    }

    /// The cells that a range or a formula names, as the file writes them: `Sheet1!$C$3:$C$10`.
    pub(super) fn cells_formula(&self, value: &AutoValue) -> Result<String, AutoError> {
        let bad = || AutoError::excel(5, "Invalid procedure call or argument");
        let range = match value {
            AutoValue::Object(range) if class_name(range) == "Range" => range.clone(),
            _ => {
                let text = text_arg(value).map_err(|_| bad())?;
                let read = |formula: &str| self.invoke_named(&self.application(), "Range", Get, &[AutoValue::text(formula.trim_start_matches('='))]);
                let found = read(&text).or_else(|_| {
                    let args = [AutoValue::text(&text), AutoValue::I4(-4150), AutoValue::I4(1), AutoValue::I4(1)];
                    read(&text_arg(&self.invoke_named(&self.application(), "ConvertFormula", Method, &args)?)?)
                });
                let Ok(AutoValue::Object(range)) = found else { return Err(bad()) };
                range
            }
        };
        let AutoValue::Object(sheet) = self.invoke_named(&range, "Worksheet", Get, &[])? else { return Err(bad()) };
        let name = text_arg(&self.invoke_named(&sheet, "Name", Get, &[])?)?;
        let address = text_arg(&self.invoke_named(&range, "Address", Get, &[])?)?;
        let plain = name.chars().enumerate().all(|(at, c)| c.is_alphanumeric() && !(at == 0 && c.is_ascii_digit()) || c == '_');
        Ok(if plain { format!("{name}!{address}") } else { format!("'{}'!{address}", name.replace('\'', "''")) })
    }
}

fn kind_of(call: &Call<'_>) -> InvokeKind {
    call.member.invoke
}

/// `XlDataLabelsType` of what labels show.
fn label_type(labels: &ChartLabels) -> i32 {
    match (labels.value, labels.category, labels.percent) {
        (_, true, true) => 5,
        (_, true, false) => 4,
        (_, false, true) => 3,
        (true, false, false) => 2,
        _ => -4142,
    }
}
