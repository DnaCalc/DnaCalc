//! The points of a series and what is drawn at them or through them (dc-3zb90): `Points` and `Point`, markers, smoothed
//! lines, slices pulled out, trendlines and error bars. Changes go through [`WorkbookAutomation::change_chart`].

use super::chart_groups::{OWNER, marks, series_mut};
use super::chart_labels::shows;
use super::chart_parts::one;
use super::ownership::class_name;
use super::report::{report, text_arg};
use super::*;
use crate::{ChartDesign, ChartSeriesSource, series_lines};
use InvokeKind::{Get, Method, Put};
use calc_doc_model::{Chart, ChartData, ChartErrorBars, ChartLabels, ChartMarker, ChartPaint, ChartSeries, ChartTrendline};
use calc_object_model::{Handler, ReportItem};

/// `XlMarkerStyle` with the symbol the file writes; the automatic one is apart.
const MARKERS: [(i32, &str); 11] = [
    (8, "circle"), (-4115, "dash"), (2, "diamond"), (-4118, "dot"), (-4142, "none"), (-4147, "picture"), (9, "plus"), (1, "square"),
    (5, "star"), (3, "triangle"), (-4168, "x"),
];
const AUTOMATIC: i32 = -4105;

/// `XlTrendlineType` with the type the file writes and what Excel names such a line.
const TRENDS: [(i32, &str, &str); 6] = [
    (-4132, "linear", "Linear"), (-4133, "log", "Log."), (3, "poly", "Poly."), (4, "power", "Power"), (5, "exp", "Expon."),
    (6, "movingAvg", "Mov. Avg."),
];

fn failed(call: &Call<'_>, class: &str) -> AutoError {
    match call.member.invoke {
        Method => AutoError::excel(1004, format!("{} method of {class} class failed", call.member.name)),
        kind => AutoError::excel(1004, format!(
            "Unable to {} the {} property of the {class} class", if kind == Get { "get" } else { "set" }, call.member.name,
        )),
    }
}

fn gone() -> AutoError {
    AutoError::excel(424, "Object required")
}

/// Gives the point its own plain color.
pub(super) fn paint_point(chart: &mut Chart, key: u32, point: u32, fill: &str) -> Result<(), AutoError> {
    let series = series_mut(chart, key)?;
    match series.points.iter_mut().find(|(at, _)| *at == point) {
        Some((_, paint)) => paint.fill = Some(fill.to_owned()),
        None => {
            series.points.push((point, ChartPaint { fill: Some(fill.to_owned()), ..Default::default() }));
            series.points.sort_by_key(|(at, _)| *at);
        }
    }
    Ok(())
}

/// A number as the file writes it, or `None` for one left out.
fn figure(value: &AutoValue) -> Result<Option<String>, AutoError> {
    if value.is_missing() {
        return Ok(None);
    }
    let number = super::report_draw::number(value)?;
    if number.is_finite() { Ok(Some(number.to_string())) } else { Err(AutoError::excel(1004, "Parameter not valid")) }
}

impl WorkbookAutomation {
    pub(super) fn register_chart_points(handlers: &mut Handlers<Self>) {
        let mut on = |interface: &str, member: &str, kind, handler: Handler<Self>| {
            handlers.on(interface, member, kind, handler);
        };
        // Markers and lines of a series.
        // Of a series and of one of its points, which has the series' marker until it gets its own.
        for interface in ["Series", "Point"] {
            on(interface, "MarkerStyle", Get, |m, t, c| {
                no_args(c)?;
                let (plot, series) = m.series_plot(t)?;
                let own = Self::own_marker(t, &series);
                let shown = m.real_chart(t, |chart| {
                    let plot = &chart.plots[plot];
                    match plot.kind.as_str() {
                        kind if own.is_some() => matches!(kind, "lineChart" | "stockChart" | "scatterChart" | "radarChart"),
                        "lineChart" | "stockChart" => marks(plot, &series),
                        "scatterChart" => series.marker.as_ref().is_none_or(|marker| marker.symbol.as_deref() != Some("none")),
                        "radarChart" => plot.style.as_deref() == Some("marker"),
                        _ => false,
                    }
                })?;
                let symbol = own.or(series.marker.as_ref()).and_then(|marker| marker.symbol.as_deref());
                // The marker that a style gives reads as an automatic one.
                let styled = symbol.is_some_and(|symbol| symbol != "none") && Self::own_marker(t, &series).is_none() && m.real_chart(t, |chart| {
                    chart.looks.style > 48 && {
                        let plain = crate::chart_styles::plain(chart);
                        let own = plain.plots.get(plot).and_then(|plot| plot.series.iter().find(|own| own.index == series.index));
                        own.and_then(|own| own.marker.as_ref()).and_then(|marker| marker.symbol.as_deref()) == symbol
                    }
                })?;
                Ok(AutoValue::I4(match symbol {
                    _ if !shown => -4142,
                    _ if styled => AUTOMATIC,
                    Some(symbol) => MARKERS.iter().find(|(_, name)| *name == symbol).map_or(AUTOMATIC, |(number, _)| *number),
                    None => AUTOMATIC,
                }))
            });
            on(interface, "MarkerStyle", Put, |m, t, c| {
                let asked = geometry::integer(one(c)?)?;
                let symbol = match MARKERS.iter().find(|(number, _)| i64::from(*number) == asked) {
                    Some((_, "picture")) => return Err(AutoError::not_modelled("Series.MarkerStyle = xlMarkerStylePicture", OWNER)),
                    Some((_, symbol)) => Some((*symbol).to_owned()),
                    None if asked == i64::from(AUTOMATIC) => None,
                    None => return Err(failed(c, class_name(t))),
                };
                m.change_marker(t, c, |marker| marker.symbol.clone_from(&symbol))
            });
            on(interface, "MarkerSize", Get, |m, t, c| {
                no_args(c)?;
                let (plot, series) = m.series_plot(t)?;
                let shown = m.real_chart(t, |chart| match chart.plots[plot].kind.as_str() {
                    "lineChart" | "stockChart" => Some(marks(&chart.plots[plot], &series)),
                    "radarChart" => Some(chart.plots[plot].style.as_deref() == Some("marker")),
                    "scatterChart" => Some(true),
                    _ => None,
                })?.ok_or_else(|| failed(c, class_name(t)))?;
                // 5 is what the file leaves out; a series that says nothing of its markers answers 9.
                Ok(AutoValue::I4(m.marker_at(t)?.map_or(if shown { 9 } else { 5 }, |marker| marker.size.unwrap_or(5) as i32)))
            });
            on(interface, "MarkerSize", Put, |m, t, c| {
                let size = u32::try_from(geometry::integer(one(c)?)?).ok().filter(|size| (2..=72).contains(size)).ok_or_else(|| failed(c, class_name(t)))?;
                m.change_marker(t, c, |marker| marker.size = Some(size))
            });
            for member in ["MarkerBackgroundColor", "MarkerForegroundColor"] {
                on(interface, member, Get, |m, t, c| {
                    no_args(c)?;
                    let paint = m.marker_at(t)?.map(|marker| marker.paint).unwrap_or_default();
                    let color = if c.member.name == "MarkerBackgroundColor" { paint.fill } else { paint.line };
                    match color.as_deref().and_then(super::chart_format::bgr) {
                        Some(color) => Ok(AutoValue::I4(color)),
                        // The automatic one.
                        None => Ok(AutoValue::I4(-1)),
                    }
                });
                on(interface, member, Put, |m, t, c| {
                    let color = u32::try_from(geometry::integer(one(c)?)?).ok().filter(|color| *color <= 0xFF_FF_FF).ok_or_else(|| failed(c, class_name(t)))?;
                    let rgb = format!("{:02X}{:02X}{:02X}", color & 0xFF, (color >> 8) & 0xFF, color >> 16);
                    m.change_marker(t, c, |marker| {
                        if c.member.name == "MarkerBackgroundColor" {
                            (marker.paint.fill, marker.paint.no_fill) = (Some(rgb.clone()), false);
                        } else {
                            (marker.paint.line, marker.paint.no_line) = (Some(rgb.clone()), false);
                        }
                    })
                });
            }
            for member in ["MarkerBackgroundColorIndex", "MarkerForegroundColorIndex"] {
                on(interface, member, Get, |m, t, c| {
                    no_args(c)?;
                    let paint = m.marker_at(t)?.unwrap_or_default().paint;
                    let (none, color) = match c.member.name.as_str() {
                        "MarkerBackgroundColorIndex" => (paint.no_fill, paint.fill),
                        _ => (paint.no_line, paint.line),
                    };
                    if none {
                        return Ok(AutoValue::I4(-4142));
                    }
                    // An automatic one answers white's place in the palette.
                    Ok(AutoValue::I4(color.as_deref().map_or(Ok(2), super::chart_format::palette_index)?))
                });
                on(interface, member, Put, |m, t, c| {
                    let index = geometry::integer(one(c)?)?;
                    let color = match index {
                        -4142 | -4105 => None,
                        _ => {
                            let color = usize::try_from(index - 1).ok().and_then(|at| calc_func::DEFAULT_PALETTE.get(at)).ok_or_else(|| failed(c, class_name(t)))?;
                            Some(color.trim_start_matches('#').to_owned())
                        }
                    };
                    let none = index == -4142;
                    m.change_marker(t, c, |marker| {
                        let paint = &mut marker.paint;
                        if c.member.name == "MarkerBackgroundColorIndex" {
                            (paint.fill, paint.no_fill) = (color.clone(), none);
                        } else {
                            (paint.line, paint.no_line) = (color.clone(), none);
                        }
                    })
                });
            }
        }
        on("Series", "Smooth", Get, |m, t, c| {
            no_args(c)?;
            if !m.of_kind(t, &["lineChart", "scatterChart", "areaChart", "bubbleChart", "line3DChart"])? {
                return Err(AutoError::excel(1004, "Application-defined or object-defined error"));
            }
            Ok(AutoValue::Bool(m.series_at(t)?.1.smooth))
        });
        on("Series", "Smooth", Put, |m, t, c| {
            let on = geometry::boolean(one(c)?)?;
            m.change_series(t, c, &["lineChart", "scatterChart"], |series| series.smooth = on)
        });
        on("Series", "InvertIfNegative", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::Bool(m.series_at(t)?.1.invert))
        });
        on("Series", "InvertIfNegative", Put, |m, t, c| {
            let on = geometry::boolean(one(c)?)?;
            m.change_series(t, c, &["barChart", "bubbleChart"], |series| series.invert = on)
        });
        for class in ["Series", "Point"] {
            on(class, "Explosion", Get, |m, t, c| {
                no_args(c)?;
                let (series, point) = (m.series_at(t)?.1, Self::point_of(t));
                let of = |at: Option<u32>| series.exploded.iter().find(|(held, _)| *held == at).map(|(_, percent)| *percent);
                Ok(AutoValue::I4(of(point).or_else(|| of(None)).unwrap_or(0) as i32))
            });
            on(class, "Explosion", Put, |m, t, c| {
                let percent = u32::try_from(geometry::integer(one(c)?)?).ok().filter(|percent| *percent <= 400).ok_or_else(|| failed(c, class_name(t)))?;
                let point = Self::point_of(t);
                m.change_series(t, c, &["pieChart", "doughnutChart"], |series| {
                    // One said for the whole series is said for each of its slices.
                    series.exploded.retain(|(at, _)| point.is_some() && *at != point);
                    if percent > 0 || point.is_some() && series.exploded.iter().any(|(at, _)| at.is_none()) {
                        series.exploded.push((point, percent));
                    }
                })
            });
        }

        // Points.
        on("Series", "Points", Method, |m, t, c| {
            m.series_at(t)?;
            let (workbook, sheet, _) = Self::report_key(t)?;
            let points = object("Points", ObjectKey::Report {
                workbook, sheet, item: ReportItem::Points(Self::chart_token(t)?, Self::held_series(t)?),
            });
            if c.arg(0).is_missing() { Ok(AutoValue::Object(points)) } else { m.point_item(&points, one(c)?) }
        });
        on("Points", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.points_there(t)? as i32))
        });
        for member in ["Item", "_Default"] {
            on("Points", member, Method, |m, t, c| m.point_item(t, one(c)?));
        }
        on("Point", "Name", Get, |m, t, c| {
            no_args(c)?;
            let place = m.series_number(t, m.series_at(t)?.0)?;
            Ok(AutoValue::text(&format!("S{}P{}", place + 1, Self::point_of(t).unwrap_or(0) + 1)))
        });
        on("Point", "Interior", Get, Self::area_interior);
        on("Point", "Format", Get, Self::paint_format);
        on("Point", "HasDataLabel", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::Bool(m.labels_shown(&Self::label_of(t)?)?.is_some()))
        });
        on("Point", "HasDataLabel", Put, |m, t, c| {
            let on = geometry::boolean(one(c)?)?;
            m.label_point_on(t, c, on)
        });
        on("Point", "ApplyDataLabels", Method, |m, t, c| {
            if c.args.iter().any(|arg| !arg.is_missing()) {
                return Err(AutoError::not_modelled("Point.ApplyDataLabels with arguments", OWNER));
            }
            m.label_point_on(t, c, true)?;
            Ok(AutoValue::Bool(true))
        });
        on("Point", "DataLabel", Get, |m, t, c| {
            no_args(c)?;
            let label = Self::label_of(t)?;
            if m.labels_shown(&label)?.is_none() {
                return Err(failed(c, "Point"));
            }
            Ok(AutoValue::Object(label))
        });

        // Trendlines.
        on("Series", "Trendlines", Method, |m, t, c| {
            m.series_at(t)?;
            let (workbook, sheet, _) = Self::report_key(t)?;
            let lines = object("Trendlines", ObjectKey::Report {
                workbook, sheet, item: ReportItem::Trendlines(Self::chart_token(t)?, Self::held_series(t)?),
            });
            if c.arg(0).is_missing() { Ok(AutoValue::Object(lines)) } else { m.trendline_item(&lines, one(c)?) }
        });
        on("Trendlines", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.series_at(t)?.1.trendlines.len() as i32))
        });
        for member in ["Item", "_Default"] {
            on("Trendlines", member, Method, |m, t, c| m.trendline_item(t, one(c)?));
        }
        on("Trendlines", "Add", Method, Self::trendline_add);
        on("Trendline", "Index", Get, |m, t, c| {
            no_args(c)?;
            m.trendline(t)?;
            Ok(AutoValue::I4(Self::trend_place(t)? as i32 + 1))
        });
        on("Trendline", "Type", Get, |m, t, c| {
            no_args(c)?;
            let kind = m.trendline(t)?.kind;
            TRENDS.iter().find(|(_, name, _)| *name == kind).map(|(number, ..)| AutoValue::I4(*number)).ok_or_else(|| failed(c, "Trendline"))
        });
        on("Trendline", "Type", Put, |m, t, c| {
            let asked = geometry::integer(one(c)?)?;
            let kind = TRENDS.iter().find(|(number, ..)| i64::from(*number) == asked).ok_or_else(|| failed(c, "Trendline"))?.1;
            m.change_trendline(t, c, |line| {
                line.kind = kind.to_owned();
                line.order = (kind == "poly").then(|| line.order.unwrap_or(2));
                line.period = (kind == "movingAvg").then(|| line.period.unwrap_or(2));
            })
        });
        for member in ["Order", "Period"] {
            on("Trendline", member, Get, |m, t, c| {
                no_args(c)?;
                let line = m.trendline(t)?;
                // A line that is no polynomial answers the order one would start with.
                let value = if c.member.name == "Order" { line.order.or(Some(2)) } else { line.period };
                value.map(|value| AutoValue::I4(value as i32)).ok_or_else(|| failed(c, "Trendline"))
            });
            on("Trendline", member, Put, |m, t, c| {
                let order = c.member.name == "Order";
                let kind = m.trendline(t)?.kind;
                let value = u32::try_from(geometry::integer(one(c)?)?).ok()
                    .filter(|value| if order { kind == "poly" && (2..=6).contains(value) } else { kind == "movingAvg" && *value >= 2 })
                    .ok_or_else(|| failed(c, "Trendline"))?;
                m.change_trendline(t, c, |line| if order { line.order = Some(value) } else { line.period = Some(value) })
            });
        }
        for member in ["Forward", "Backward", "Forward2", "Backward2", "Intercept"] {
            on("Trendline", member, Get, |m, t, c| {
                no_args(c)?;
                let line = m.trendline(t)?;
                let text = match c.member.name.as_str() {
                    // A computed one answers 0.
                    "Intercept" => line.intercept,
                    name if name.starts_with("Forward") => line.forward,
                    _ => line.backward,
                };
                text.map_or(Ok(0.), |text| text.parse::<f64>()).map(AutoValue::R8).map_err(|_| failed(c, "Trendline"))
            });
            on("Trendline", member, Put, |m, t, c| {
                let text = figure(one(c)?)?;
                let name = c.member.name.as_str();
                if name != "Intercept" && text.as_ref().is_some_and(|text| text.starts_with('-')) {
                    return Err(failed(c, "Trendline"));
                }
                m.change_trendline(t, c, |line| {
                    let place = match name {
                        "Intercept" => &mut line.intercept,
                        name if name.starts_with("Forward") => &mut line.forward,
                        _ => &mut line.backward,
                    };
                    place.clone_from(&text);
                })
            });
        }
        on("Trendline", "InterceptIsAuto", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::Bool(m.trendline(t)?.intercept.is_none()))
        });
        on("Trendline", "InterceptIsAuto", Put, |m, t, c| {
            if !geometry::boolean(one(c)?)? {
                return Err(AutoError::not_modelled("Trendline.InterceptIsAuto = False", OWNER));
            }
            m.change_trendline(t, c, |line| line.intercept = None)
        });
        on("Trendline", "NameIsAuto", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::Bool(m.trendline(t)?.name.is_none()))
        });
        on("Trendline", "NameIsAuto", Put, |m, t, c| {
            let (automatic, name) = (geometry::boolean(one(c)?)?, m.invoke_named(t, "Name", Get, &[])?);
            let name = if automatic { None } else { Some(text_arg(&name)?) };
            m.change_trendline(t, c, |line| line.name.clone_from(&name))
        });
        on("Trendline", "Name", Put, |m, t, c| {
            let name = Some(text_arg(one(c)?)?).filter(|name| !name.is_empty());
            m.change_trendline(t, c, |line| line.name.clone_from(&name))
        });
        for member in ["DisplayEquation", "DisplayRSquared"] {
            on("Trendline", member, Get, |m, t, c| {
                no_args(c)?;
                let line = m.trendline(t)?;
                Ok(AutoValue::Bool(if c.member.name == "DisplayEquation" { line.shows_equation } else { line.shows_r_squared }))
            });
            on("Trendline", member, Put, |m, t, c| {
                let on = geometry::boolean(one(c)?)?;
                if on && m.trendline(t)?.kind == "movingAvg" {
                    return Err(failed(c, "Trendline"));
                }
                m.change_trendline(t, c, |line| if c.member.name == "DisplayEquation" { line.shows_equation = on } else { line.shows_r_squared = on })
            });
        }
        on("Trendline", "DataLabel", Get, |m, t, c| {
            no_args(c)?;
            let line = m.trendline(t)?;
            if !line.shows_equation && !line.shows_r_squared {
                return Err(failed(c, "Trendline"));
            }
            Ok(AutoValue::Object(object("DataLabel", t.key.clone())))
        });
        on("Trendline", "Name", Get, |m, t, c| {
            no_args(c)?;
            let line = m.trendline(t)?;
            if let Some(name) = &line.name {
                return Ok(AutoValue::text(name));
            }
            let name = text_arg(&m.series_name_get(t, c)?)?;
            let kind = TRENDS.iter().find(|(_, kind, _)| *kind == line.kind).map_or("", |(.., said)| said);
            Ok(AutoValue::text(&match line.period.filter(|_| line.kind == "movingAvg") {
                Some(period) => format!("{period} per. {kind} ({name})"),
                None => format!("{kind} ({name})"),
            }))
        });
        on("Trendline", "Delete", Method, |m, t, c| {
            no_args(c)?;
            m.trendline(t)?;
            let (key, place) = (Self::held_series(t)?, Self::trend_place(t)?);
            m.change_chart(t, c, |chart| {
                series_mut(chart, key)?.trendlines.remove(place);
                Ok(())
            })?;
            Ok(AutoValue::Bool(true))
        });

        // Error bars.
        on("Series", "HasErrorBars", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::Bool(!m.series_at(t)?.1.error_bars.is_empty()))
        });
        on("Series", "HasErrorBars", Put, |m, t, c| {
            let on = geometry::boolean(one(c)?)?;
            if on != m.series_at(t)?.1.error_bars.is_empty() {
                return Ok(AutoValue::Empty);
            }
            m.put_error_bars(t, c, &[None], on.then(|| ("both", "stdErr", None)), [None, None])
        });
        on("Series", "ErrorBar", Method, Self::series_error_bar);
        on("Series", "ErrorBars", Get, |m, t, c| {
            no_args(c)?;
            if m.series_at(t)?.1.error_bars.is_empty() {
                return Err(failed(c, "Series"));
            }
            let (workbook, sheet, _) = Self::report_key(t)?;
            Ok(report(workbook, sheet, "ErrorBars", ReportItem::ErrorBars(Self::chart_token(t)?, Self::held_series(t)?)))
        });
        on("ErrorBars", "Delete", Method, |m, t, c| {
            no_args(c)?;
            m.put_error_bars(t, c, &[None], None, [None, None])?;
            Ok(AutoValue::Bool(true))
        });
        on("ErrorBars", "Name", Get, |m, t, c| {
            no_args(c)?;
            let place = m.series_number(t, m.series_at(t)?.0)?;
            Ok(AutoValue::text(&format!("S{}E", place + 1)))
        });
        on("ErrorBars", "EndStyle", Get, |m, t, c| {
            no_args(c)?;
            let bars = m.series_at(t)?.1.error_bars;
            Ok(AutoValue::I4(if bars.first().ok_or_else(gone)?.end_cap { 1 } else { 2 }))
        });
        on("ErrorBars", "EndStyle", Put, |m, t, c| {
            let cap = match geometry::integer(one(c)?)? { 1 => true, 2 => false, _ => return Err(failed(c, "ErrorBars")) };
            let key = Self::held_series(t)?;
            m.change_chart(t, c, |chart| {
                series_mut(chart, key)?.error_bars.iter_mut().for_each(|bars| bars.end_cap = cap);
                Ok(())
            })
        });
    }

    fn of_kind(&self, target: &ObjectRef, kinds: &[&str]) -> Result<bool, AutoError> {
        let (plot, _) = self.series_plot(target)?;
        self.real_chart(target, |chart| kinds.contains(&chart.plots[plot].kind.as_str()))
    }

    /// Changes the series an object denotes or belongs to, in a plot of one of `kinds`.
    fn change_series(
        &self, target: &ObjectRef, call: &Call<'_>, kinds: &[&str], change: impl Fn(&mut calc_doc_model::ChartSeries),
    ) -> Reply {
        if !self.of_kind(target, kinds)? {
            return Err(failed(call, class_name(target)));
        }
        let key = Self::held_series(target)?;
        self.change_chart(target, call, |chart| {
            change(series_mut(chart, key)?);
            Ok(())
        })
    }

    fn change_marker(&self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&mut ChartMarker)) -> Reply {
        self.change_series(target, call, &["lineChart", "scatterChart", "radarChart", "stockChart"], |series| {
            let point = Self::point_of(target);
            let mut marker = Self::own_marker(target, series).or(series.marker.as_ref()).cloned().unwrap_or_default();
            change(&mut marker);
            match point {
                None => series.marker = Some(marker),
                Some(point) => {
                    series.point_markers.retain(|(at, _)| *at != point);
                    series.point_markers.push((point, marker));
                    series.point_markers.sort_by_key(|(at, _)| *at);
                }
            }
        })
    }

    /// The marker of the target's point, where it has one of its own.
    fn own_marker<'a>(target: &ObjectRef, series: &'a ChartSeries) -> Option<&'a ChartMarker> {
        let point = Self::point_of(target)?;
        series.point_markers.iter().find(|(at, _)| *at == point).map(|(_, marker)| marker)
    }

    fn marker_at(&self, target: &ObjectRef) -> Result<Option<ChartMarker>, AutoError> {
        let (_, series) = self.series_at(target)?;
        Ok(Self::own_marker(target, &series).cloned().or(series.marker))
    }

    /// The zero-based point of a point or a thing of one.
    pub(super) fn point_of(target: &ObjectRef) -> Option<u32> {
        match &target.key {
            ObjectKey::Report { item: ReportItem::Point(_, _, point), .. } => Some(*point),
            _ => None,
        }
    }

    /// The points of a series, with the slice "Other" of a pie that has a second plot.
    pub(super) fn points_there(&self, target: &ObjectRef) -> Result<usize, AutoError> {
        let (plot, _) = self.series_plot(target)?;
        let more = self.real_chart(target, |chart| chart.plots[plot].kind == "ofPieChart")?;
        Ok(self.point_count(target, self.series_at(target)?.0)? + usize::from(more))
    }

    fn point_item(&self, target: &ObjectRef, index: &AutoValue) -> Reply {
        let point = Self::point_index(index, self.points_there(target)?)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        Ok(report(workbook, sheet, "Point", ReportItem::Point(Self::chart_token(target)?, Self::held_series(target)?, point)))
    }

    /// The color a point is drawn in: its own, else the series'.
    pub(super) fn point_color(&self, target: &ObjectRef, point: u32) -> Result<Option<String>, AutoError> {
        let (place, _) = self.series_at(target)?;
        let part = Self::chart_token(target)?;
        self.read_host(target, |session, sheet, _| {
            let mut view = session.host().chart_view_by_part(sheet, &part, true).ok_or_else(gone)?;
            let (varied, series) = std::mem::take(&mut view.plots).into_iter()
                .flat_map(|plot| { let varied = plot.vary_colors && plot.series.len() == 1; plot.series.into_iter().map(move |series| (varied, series)) })
                .nth(place).ok_or_else(gone)?;
            match series.points.into_iter().find(|(at, _)| *at == point as usize).and_then(|(_, paint)| paint.fill) {
                Some(own) => Ok(Some(own)),
                None if varied && !series.explicit_color => {
                    Ok(Some(crate::chart::automatic_colour(&view.palette, point as usize, series.values.len())))
                }
                None => Ok(Some(series.color)),
            }
        })
    }

    /// The label object of a point.
    fn label_of(target: &ObjectRef) -> Result<ObjectRef, AutoError> {
        let (workbook, sheet, _) = Self::report_key(target)?;
        let point = Self::point_of(target).ok_or_else(geometry::type_mismatch)?;
        Ok(object("DataLabel", ObjectKey::Report {
            workbook, sheet, item: ReportItem::DataLabel(Self::chart_token(target)?, Self::held_series(target)?, point),
        }))
    }

    fn label_point_on(&self, target: &ObjectRef, call: &Call<'_>, on: bool) -> Reply {
        let label = Self::label_of(target)?;
        if self.labels_shown(&label)?.is_some() == on {
            return Ok(AutoValue::Empty);
        }
        if !on {
            self.invoke_named(&label, "Delete", Method, &[])?;
            return Ok(AutoValue::Empty);
        }
        let point = Self::point_of(target).ok_or_else(geometry::type_mismatch)?;
        let mut labels = self.labels_state(target)?.0.unwrap_or_default();
        if labels.deleted {
            labels = ChartLabels { points: labels.points, ..Default::default() };
        }
        let own = if shows(&labels) { ChartLabels { points: Vec::new(), ..labels.clone() } } else { ChartLabels { value: true, ..Default::default() } };
        labels.points.retain(|(at, _)| *at != point);
        labels.points.push((point, own));
        labels.points.sort_by_key(|(at, _)| *at);
        self.labels_command(target, call, Some(labels))
    }

    fn trend_place(target: &ObjectRef) -> Result<usize, AutoError> {
        match &target.key {
            ObjectKey::Report { item: ReportItem::Trendline(_, _, place), .. } => Ok(*place as usize),
            _ => Err(geometry::type_mismatch()),
        }
    }

    fn trendline(&self, target: &ObjectRef) -> Result<ChartTrendline, AutoError> {
        let place = Self::trend_place(target)?;
        self.series_at(target)?.1.trendlines.into_iter().nth(place).ok_or_else(gone)
    }

    /// The text beside a trendline: its equation, its R², or both in two lines.
    pub(super) fn trendline_text(&self, target: &ObjectRef) -> Reply {
        let line = self.trendline(target)?;
        let ((plot, _), (at, _), part) = (self.series_plot(target)?, self.series_at(target)?, Self::chart_token(target)?);
        self.read_host(target, |session, sheet, _| {
            let view = session.host().chart_view_by_part(sheet, &part, true).ok_or_else(gone)?;
            let scatter = matches!(view.plots.get(plot).ok_or_else(gone)?.kind, crate::chart::ChartKind::Scatter | crate::chart::ChartKind::Bubble);
            let series = view.plots.iter().flat_map(|plot| &plot.series).nth(at).ok_or_else(gone)?;
            // Categories count from 1, and so do the points of a scatter without numbers along.
            let along: Vec<Option<f64>> = series.categories.iter().map(|value| match value.as_ref()?.core_ref() { calc_doc_model::value::CoreRef::Number(n) if n.is_finite() => Some(n), _ => None }).collect();
            let numbered = !scatter || along.iter().all(Option::is_none);
            let points: Vec<(f64, f64)> = series.values.iter().enumerate()
                .filter_map(|(j, y)| Some((if numbered { j as f64 + 1. } else { along.get(j).copied().flatten()? }, (*y)?)))
                .collect();
            let fitted = crate::trendline::Fitted::new(&line, &points).ok_or_else(gone)?;
            let lines = fitted.label(&line, &view.format_profile, view.date_system).iter().map(|line| line.iter().map(|(text, _)| text.as_str()).collect::<String>()).collect::<Vec<_>>();
            Ok(AutoValue::text(&lines.join("\n")))
        })
    }

    /// The number format of the text beside a trendline, where `target` is that.
    pub(super) fn trendline_format(&self, target: &ObjectRef) -> Result<Option<String>, AutoError> {
        if Self::trend_place(target).is_err() {
            return Ok(None);
        }
        Ok(Some(self.trendline(target)?.label_format.unwrap_or_else(|| "General".into())))
    }

    pub(super) fn put_trendline_format(&self, target: &ObjectRef, call: &Call<'_>, code: &str) -> Reply {
        let code = Some(code.to_owned()).filter(|code| !code.eq_ignore_ascii_case("general"));
        self.change_trendline(target, call, |line| line.label_format.clone_from(&code))
    }

    fn trendline_item(&self, target: &ObjectRef, index: &AutoValue) -> Reply {
        let place = Self::point_index(index, self.series_at(target)?.1.trendlines.len())?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        Ok(report(workbook, sheet, "Trendline", ReportItem::Trendline(Self::chart_token(target)?, Self::held_series(target)?, place)))
    }

    fn change_trendline(&self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&mut ChartTrendline)) -> Reply {
        let (key, place) = (Self::held_series(target)?, Self::trend_place(target)?);
        self.change_chart(target, call, |chart| {
            change(series_mut(chart, key)?.trendlines.get_mut(place).ok_or_else(gone)?);
            Ok(())
        })
    }

    /// `Trendlines.Add(Type, Order, Period, Forward, Backward, Intercept, DisplayEquation, DisplayRSquared, Name)`.
    fn trendline_add(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let bad = || failed(call, "Trendlines");
        let whole = |at: usize| match call.arg(at) {
            value if value.is_missing() => Ok(None),
            value => geometry::integer(value).and_then(|value| u32::try_from(value).map(Some).map_err(|_| bad())),
        };
        let asked = if call.arg(0).is_missing() { -4132 } else { geometry::integer(call.arg(0))? };
        let kind = TRENDS.iter().find(|(number, ..)| i64::from(*number) == asked).ok_or_else(bad)?.1;
        let shows = |at: usize| if call.arg(at).is_missing() { Ok(false) } else { geometry::boolean(call.arg(at)) };
        let line = ChartTrendline {
            kind: kind.to_owned(),
            order: if kind == "poly" { Some(whole(1)?.unwrap_or(2)) } else { None },
            period: if kind == "movingAvg" { Some(whole(2)?.unwrap_or(2)) } else { None },
            forward: figure(call.arg(3))?,
            backward: figure(call.arg(4))?,
            intercept: figure(call.arg(5))?,
            shows_equation: shows(6)?,
            shows_r_squared: shows(7)?,
            name: if call.arg(8).is_missing() { None } else { Some(text_arg(call.arg(8))?).filter(|name| !name.is_empty()) },
            ..ChartTrendline::default()
        };
        let (plot, series) = self.series_plot(target)?;
        let (can, place) = self.real_chart(target, |chart| {
            let mut order: Vec<_> = chart.plots.iter().flat_map(|plot| &plot.series).map(|series| series.index).collect();
            order.sort_unstable();
            (series_lines(&chart.plots[plot])[1], order.iter().position(|index| *index == series.index))
        })?;
        if !can {
            return Err(AutoError::excel(0x8000_4005_u32 as i32, "Method 'Add' of object 'Trendlines' failed"));
        }
        if line.order.is_some_and(|order| !(2..=6).contains(&order)) || line.period.is_some_and(|period| period < 2) {
            return Err(bad());
        }
        self.design_chart(target, call, &[ChartDesign::Trendline { series: place.ok_or_else(gone)?, line }])?;
        self.trendline_item(target, &AutoValue::I4(self.series_at(target)?.1.trendlines.len() as i32))
    }

    /// The error bars of a series in these directions: of one sort, or none.
    fn put_error_bars(
        &self, target: &ObjectRef, call: &Call<'_>, ways: &[Option<&str>], bars: Option<(&str, &str, Option<String>)>,
        amounts: [Option<ChartData>; 2],
    ) -> Reply {
        let (plot, _) = self.series_plot(target)?;
        let (can, points) = self.real_chart(target, |chart| {
            let plot = &chart.plots[plot];
            (series_lines(plot)[0], matches!(plot.kind.as_str(), "scatterChart" | "bubbleChart"))
        })?;
        // Excel takes amounts of their own along X for a column too, and gives it its only error bars.
        let own = bars.as_ref().is_some_and(|bars| bars.1 == "cust");
        if bars.is_some() && !can || ways.contains(&Some("x")) && !points && !own {
            return Err(failed(call, "Series"));
        }
        // Points have them both ways; other series only along the values, without saying so.
        let ways: Vec<Option<&str>> = match ways {
            [None] if points => vec![Some("x"), Some("y")],
            _ if points => ways.to_vec(),
            _ => vec![None],
        };
        let key = Self::held_series(target)?;
        self.change_chart(target, call, |chart| {
            let held = &mut series_mut(chart, key)?.error_bars;
            held.retain(|bars| !ways.contains(&bars.direction.as_deref()));
            for way in &ways {
                if let Some((kind, sort, value)) = &bars {
                    held.push(ChartErrorBars {
                        direction: way.map(str::to_owned),
                        kind: Some((*kind).to_owned()),
                        value_type: Some((*sort).to_owned()),
                        value: value.clone(),
                        plus: amounts[0].clone(),
                        minus: amounts[1].clone(),
                        end_cap: true,
                        ..Default::default()
                    });
                }
            }
            Ok(())
        })
    }

    /// The amounts of custom error bars: a range, an array, one number for all points, or a formula, which the macro
    /// recorder writes in R1C1.
    fn error_amounts(&self, target: &ObjectRef, amount: &AutoValue) -> Result<Option<ChartData>, AutoError> {
        let (_, sheet, _) = Self::report_key(target)?;
        let wrong = |_: String| AutoError::excel(1004, "Application-defined or object-defined error");
        let area = match amount {
            AutoValue::Empty | AutoValue::Missing => return Ok(None),
            AutoValue::Object(_) => {
                let range = self.source_range(target, amount, sheet)?;
                let [area] = range.areas() else { return Err(AutoError::excel(1004, "")) };
                Some(*area)
            }
            _ => None,
        };
        self.read_host(target, |session, _, _| {
            let host = session.host();
            let read = |text: &str| crate::chart::amounts_of_text(host, sheet, text).map_err(wrong);
            match (area, amount) {
                (Some(area), _) => {
                    let name = host.model().sheet_by_id(area.sheet()).map(|sheet| sheet.name().text().to_string_lossy()).ok_or_else(geometry::type_mismatch)?;
                    let cells = geometry::address(&ReferenceLike::area(area), AddressOptions::default(), None)?;
                    read(&format!("'{}'!{cells}", name.replace('\'', "''")))
                }
                (None, AutoValue::Text(text)) => {
                    let text = text.to_string_lossy();
                    read(&text).or_else(|why| {
                        let a1 = crate::c_api_commands::r1c1_text_to_a1(text.trim_start_matches('='), || Ok((1, 1)));
                        a1.map_err(|_| why).and_then(|a1| read(&a1))
                    })
                }
                (None, AutoValue::Array(array)) => match super::report_draw::literal_series_source(array, true, &host.entry_environment())? {
                    ChartSeriesSource::Literal(data) => Ok(Some(data)),
                    ChartSeriesSource::Reference(text) => read(&text),
                },
                (None, number) => {
                    let number = figure(number)?.ok_or_else(geometry::type_mismatch)?;
                    read(&format!("={{{number}}}"))
                }
            }
        })
    }

    /// `Series.ErrorBar(Direction, Include, Type, Amount, MinusValues)`.
    fn series_error_bar(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let bad = || failed(call, "Series");
        let number = |at: usize| geometry::integer(call.arg(at));
        let way = match number(0)? { 1 => "y", -4168 => "x", _ => return Err(bad()) };
        let kind = match number(1)? { 1 => Some("both"), 2 => Some("plus"), 3 => Some("minus"), -4142 => None, _ => return Err(bad()) };
        let sort = match number(2)? {
            1 => "fixedVal",
            2 => "percentage",
            -4155 => "stdDev",
            4 => "stdErr",
            -4114 => "cust",
            _ => return Err(bad()),
        };
        if sort == "cust" {
            // An amount for the other side alone does not fit; none at all is another error.
            let given = [3, 4].iter().any(|at| !matches!(call.arg(*at), AutoValue::Empty | AutoValue::Missing));
            let plain = || if given { geometry::type_mismatch() } else { AutoError::excel(1004, "Application-defined or object-defined error") };
            let sides = kind.map(|kind| (kind != "minus", kind != "plus"));
            let mut amounts = [None, None];
            for (at, wanted) in [(0, sides.is_some_and(|sides| sides.0)), (1, sides.is_some_and(|sides| sides.1))] {
                if wanted {
                    amounts[at] = Some(self.error_amounts(target, call.arg(3 + at))?.ok_or_else(plain)?);
                }
            }
            self.put_error_bars(target, call, &[Some(way)], kind.map(|kind| (kind, sort, None)), amounts)?;
            return Ok(AutoValue::Empty);
        }
        let amount = figure(call.arg(3))?.filter(|_| sort != "stdErr");
        if sort != "stdErr" && kind.is_some() && amount.is_none() {
            return Err(bad());
        }
        self.put_error_bars(target, call, &[Some(way)], kind.map(|kind| (kind, sort, amount)), [None, None])?;
        Ok(AutoValue::Empty)
    }
}
