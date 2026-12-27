//! Series, chart-area and plot-area fills of a macro (dc-oxh8w.19, dc-oxh8w.31): `Interior.Color` and
//! `Format.Fill.ForeColor.RGB` of a series (`WorkbookCommand::ChartSeriesStyle`, the command the chart pane's series
//! colour uses) and of the chart area and the plot area (`WorkbookCommand::ChartAreaStyle`); the retained writer saves
//! the `c:spPr` fills. Borders (`Border.Color`, `LineStyle`) are dc-oxh8w.61.

use super::report::report;
use super::*;
use crate::WorkbookCommand;
use calc_object_model::{Paint, PaintLevel, ReportItem};

/// The BGR number VBA uses for a six-digit RGB colour.
pub(super) fn bgr(rgb: &str) -> Option<i32> {
    let rgb = u32::from_str_radix(rgb, 16).ok()?;
    let (r, g, b) = ((rgb >> 16) & 0xFF, (rgb >> 8) & 0xFF, rgb & 0xFF);
    Some((r | (g << 8) | (b << 16)) as i32)
}

/// The palette entry nearest a color, as the cell borders answer.
pub(super) fn palette_index(rgb: &str) -> Result<i32, AutoError> {
    let value = u32::from_str_radix(rgb, 16).map_err(|_| AutoError::excel(424, "Object required"))?;
    let channels = |v: u32| [(v >> 16) & 0xFF, (v >> 8) & 0xFF, v & 0xFF].map(i64::from);
    let wanted = channels(value);
    let nearest = calc_func::DEFAULT_PALETTE.iter().enumerate().min_by_key(|(_, p)| {
        let have = channels(u32::from_str_radix(p.trim_start_matches('#'), 16).unwrap_or(0));
        (0..3).map(|i| (have[i] - wanted[i]).pow(2)).sum::<i64>()
    });
    Ok(nearest.map_or(1, |(i, _)| i as i32 + 1))
}

impl WorkbookAutomation {
    pub(super) fn series_interior(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.series_at(target)?;
        let part = Self::chart_token(target)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        Ok(report(
            workbook,
            sheet,
            "Interior",
            ReportItem::SeriesInterior(part, Self::held_series(target)?),
        ))
    }

    /// `Series.Format`, `ChartArea.Format` and `PlotArea.Format`.
    pub(super) fn paint_format(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let paint = match &target.key {
            ObjectKey::Report {
                item: ReportItem::ChartArea(_),
                ..
            } => Paint::Area,
            ObjectKey::Report {
                item: ReportItem::PlotArea(_),
                ..
            } => Paint::Plot,
            ObjectKey::Report {
                item: ReportItem::Point(_, key, point),
                ..
            } => Paint::Point(*key, *point),
            _ => {
                self.series_at(target)?;
                Paint::Series(Self::held_series(target)?)
            }
        };
        self.paint_child(target, paint, PaintLevel::Format, "ChartFormat")
    }

    /// `ChartArea.Interior` and `PlotArea.Interior`.
    pub(super) fn area_interior(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let paint = match &target.key {
            ObjectKey::Report {
                item: ReportItem::Point(_, key, point),
                ..
            } => Paint::Point(*key, *point),
            ObjectKey::Report {
                item: ReportItem::PlotArea(_),
                ..
            } => Paint::Plot,
            _ => Paint::Area,
        };
        self.paint_child(target, paint, PaintLevel::Interior, "Interior")
    }

    /// `ChartFormat.Line`. (dc-3zb90)
    pub(super) fn paint_line(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        match Self::chart_paint_of(target) {
            Some((paint, PaintLevel::Format)) => self.paint_child(target, paint, PaintLevel::Line, "LineFormat"),
            _ => Err(geometry::type_mismatch()),
        }
    }

    /// The chart paint an object is a part of, and which part.
    pub(super) fn chart_paint_of(target: &ObjectRef) -> Option<(Paint, PaintLevel)> {
        match &target.key {
            ObjectKey::Report { item: ReportItem::ChartPaint(_, paint, level), .. } => Some((*paint, *level)),
            _ => None,
        }
    }

    /// The `Border` that is the same outline as a `Format.Line`.
    fn line_border(target: &ObjectRef) -> Result<ObjectRef, AutoError> {
        let (part, (workbook, sheet, _)) = (Self::chart_token(target)?, Self::report_key(target)?);
        if Self::element_of(target).is_some() && Self::chart_paint_of(target).is_none() {
            return Ok(target.clone());
        }
        let item = match Self::chart_paint_of(target) {
            Some((Paint::Series(key), _)) => ReportItem::SeriesBorder(part, key),
            Some((paint @ (Paint::Area | Paint::Plot), _)) => ReportItem::ChartBorder(part, paint == Paint::Plot),
            Some((paint @ Paint::Point(..), _)) => ReportItem::ChartPaint(part, paint, PaintLevel::Line),
            _ => return Err(geometry::type_mismatch()),
        };
        Ok(object("Border", ObjectKey::Report { workbook, sheet, item }))
    }

    /// `Format.Line.Visible`, `.Weight`, `.DashStyle` and `.ForeColor.RGB` of a series, the chart area or the plot area.
    pub(super) fn chart_line_get(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let member = call.member.name.as_str();
        if let Some(answer) = self.unstated_line(target, member)? {
            return Ok(answer);
        }
        let border = self.border_state(&Self::line_border(target)?)?;
        if matches!(Self::element_of(target), Some(calc_object_model::ChartElement::Group(..))) {
            match (member, border.none) {
                ("Weight", true) => return Ok(AutoValue::R4(i32::MIN as f32)),
                ("DashStyle", true) => return Ok(AutoValue::I4(-2)),
                ("RGB", true) => return Ok(AutoValue::I4(0xFF_FF_FF)),
                ("RGB", false) if border.color.is_none() => return Ok(AutoValue::I4(0)),
                _ => {}
            }
        }
        let unstated = || AutoError::not_modelled(format!("LineFormat.{member} of a line in the chart's own style"), "dc-yship");
        // Without a line of its own a line chart's series answers three points, and a column's a width that is no width and
        // black (Excel 16.0.20625).
        let own_style = match Self::chart_paint_of(target) {
            Some((Paint::Series(_), _)) => Some(self.is_line(target)?),
            _ => None,
        };
        match member {
            "Visible" => Ok(AutoValue::I4(if border.none { 0 } else { -1 })),
            "Weight" => match (border.width, own_style) {
                (Some(width), _) => Ok(AutoValue::R4((f64::from(width) / 12700.) as f32)),
                (None, Some(true)) => Ok(AutoValue::R4(3.)),
                (None, Some(false)) => Ok(AutoValue::R4(i32::MIN as f32)),
                (None, None) if Self::element_of(target).is_some() && Self::chart_paint_of(target).is_none() => {
                    // The theme's line, where the part of the chart states none.
                    let part = Self::chart_token(target)?;
                    let pixels = self.read_host(target, |session, sheet, _| {
                        Ok(session.host().chart_view_by_part(sheet, &part, true).map_or(1., |view| view.defaults.grid_width))
                    })?;
                    Ok(AutoValue::R4((pixels * 0.75) as f32))
                }
                (None, None) => Ok(AutoValue::R4(i32::MIN as f32)),
            },
            "RGB" => match border.color.as_deref().map_or(Ok(None), |color| self.chart_shows(target, color))? {
                Some(color) => Ok(AutoValue::I4(color)),
                None => match Self::chart_paint_of(target) {
                    // The line of a line chart has the color of its series.
                    Some((paint @ Paint::Series(_), _)) if own_style == Some(true) => self.paint_color(target, call, paint),
                    Some((Paint::Series(_), _)) => Ok(AutoValue::I4(0)),
                    _ => Err(unstated()),
                },
            },
            "DashStyle" => {
                let dash = border.dash.as_deref().unwrap_or("solid");
                super::drawing_facts::DASHES.iter().find(|(_, name)| *name == dash).map(|(number, _)| AutoValue::I4(*number)).ok_or_else(unstated)
            }
            _ => Err(geometry::type_mismatch()),
        }
    }

    fn is_line(&self, target: &ObjectRef) -> Result<bool, AutoError> {
        let (plot, _) = self.series_plot(target)?;
        self.real_chart(target, |chart| matches!(chart.plots[plot].kind.as_str(), "lineChart" | "scatterChart" | "radarChart"))
    }

    pub(super) fn chart_line_put(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let value = super::chart_parts::one(call)?;
        let bad = || AutoError::excel(-2147024809, "The specified value is out of range.");
        let line = Self::line_border(target)?;
        let mut border = self.border_state(&line)?;
        match call.member.name.as_str() {
            "Visible" => {
                border.none = match geometry::integer(value)? {
                    0 => true,
                    -1 | 1 => false,
                    _ => return Err(bad()),
                };
            }
            "Weight" => {
                let points = super::report_draw::number(value)?;
                if !(0.0..=1584.0).contains(&points) {
                    return Err(bad());
                }
                border.width = Some((points * 12700.).round() as u32);
            }
            "DashStyle" => {
                let asked = geometry::integer(value)?;
                let dash = super::drawing_facts::DASHES.iter().find(|(number, _)| i64::from(*number) == asked).ok_or_else(bad)?.1;
                border.dash = Some(dash.to_owned());
            }
            "RGB" => {
                let color = u32::try_from(geometry::integer(value)?).ok().filter(|color| *color <= 0xFF_FF_FF).ok_or_else(bad)?;
                border.color = Some(format!("{:02X}{:02X}{:02X}", color & 0xFF, (color >> 8) & 0xFF, color >> 16));
                border.none = false;
            }
            _ => return Err(geometry::type_mismatch()),
        }
        self.put_border(&line, call, border)
    }

    pub(super) fn paint_child(
        &self,
        target: &ObjectRef,
        paint: Paint,
        level: PaintLevel,
        interface: &'static str,
    ) -> Reply {
        let part = Self::chart_token(target)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        Ok(report(
            workbook,
            sheet,
            interface,
            ReportItem::ChartPaint(part, paint, level),
        ))
    }

    /// `ChartFormat.Fill` and `ChartFillFormat.ForeColor`: one level further down the same paint.
    pub(super) fn paint_next(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        match &target.key {
            ObjectKey::Report {
                item: ReportItem::ChartPaint(_, paint, PaintLevel::Format),
                ..
            } => self.paint_child(target, *paint, PaintLevel::Fill, "FillFormat"),
            ObjectKey::Report {
                item: ReportItem::ChartPaint(_, paint, PaintLevel::Fill),
                ..
            } => self.paint_child(target, *paint, PaintLevel::ForeColor, "ColorFormat"),
            ObjectKey::Report {
                item: ReportItem::ChartPaint(_, paint, PaintLevel::Line),
                ..
            } => self.paint_child(target, *paint, PaintLevel::LineColor, "ColorFormat"),
            _ => Err(geometry::type_mismatch()),
        }
    }

    /// `Chart.ChartArea` and `Chart.PlotArea`.
    pub(super) fn chart_area(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let part = Self::chart_token(target)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        Ok(report(
            workbook,
            sheet,
            "ChartArea",
            ReportItem::ChartArea(part),
        ))
    }
    pub(super) fn chart_plot_area(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let part = Self::chart_token(target)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        Ok(report(
            workbook,
            sheet,
            "PlotArea",
            ReportItem::PlotArea(part),
        ))
    }

    /// What an `Interior` or `ColorFormat` object of a chart paints: a series, the chart area or the plot area.
    pub(super) fn paint_of(target: &ObjectRef) -> Option<Paint> {
        match &target.key {
            ObjectKey::Report {
                item: ReportItem::SeriesInterior(_, place),
                ..
            } => Some(Paint::Series(*place)),
            ObjectKey::Report {
                item: ReportItem::ChartPaint(_, paint, PaintLevel::Interior | PaintLevel::ForeColor),
                ..
            } => Some(*paint),
            _ => None,
        }
    }

    /// The colour a chart paint is drawn in now, as the BGR number VBA uses: a series' drawn colour; the chart area's and
    /// the plot area's stated fill, else white (Excel's answer for an unstated one is asked in RUN-ON-WINDOWS).
    pub(super) fn paint_color(&self, target: &ObjectRef, call: &Call<'_>, paint: Paint) -> Reply {
        no_args(call)?;
        let part = Self::chart_token(target)?;
        let color = match paint {
            Paint::Series(_) => {
                let (place, _) = self.series_at(target)?;
                self.read_host(target, |s, sheet, _| {
                let view = s.host().chart_view_by_part(sheet, &part, true);
                Ok(view
                    .and_then(|c| {
                        c.plots
                            .into_iter()
                            .flat_map(|p| p.series)
                            .nth(place)
                    })
                    .map(|s| s.color))
                })?
            }
            Paint::Point(_, point) => self.point_color(target, point)?,
            Paint::Area => self.real_chart(target, |c| {
                Some(c.area_fill.clone().unwrap_or_else(|| "FFFFFF".into()))
            })?,
            Paint::Plot => self.real_chart(target, |c| {
                Some(c.plot_fill.clone().unwrap_or_else(|| "FFFFFF".into()))
            })?,
        };
        let value = color
            .map_or(Ok(None), |c| self.chart_shows(target, &c))?
            .ok_or_else(|| AutoError::excel(424, "Object required"))?;
        Ok(AutoValue::I4(value))
    }

    /// `Interior.Color` of a series: the colour the chart draws it in, as the BGR number VBA uses.
    pub(super) fn interior_color(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if let Some(value) = self.sought_color(target, call)? {
            return Ok(value);
        }
        if matches!(
            target.key,
            ObjectKey::RangeFormat(_) | ObjectKey::ShownFormat(_) | ObjectKey::Style { .. }
        ) || super::formatting::is_condition_part(target)
        {
            return self.range_interior_get(target, call);
        }
        match Self::paint_of(target) {
            // A cell range's interior is dc-oxh8w.2's; its handler takes this member over for ranges.
            None => Err(AutoError::not_modelled(
                "Range.Interior.Color",
                "dc-oxh8w.2",
            )),
            Some(paint) => self.paint_color(target, call, paint),
        }
    }

    pub(super) fn interior_put_color(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if let Some(value) = self.sought_color(target, call)? {
            return Ok(value);
        }
        if matches!(
            target.key,
            ObjectKey::RangeFormat(_) | ObjectKey::ShownFormat(_) | ObjectKey::Style { .. }
        ) || super::formatting::is_condition_part(target)
        {
            return self.range_interior_put(target, call);
        }
        let paint = Self::paint_of(target)
            .ok_or_else(|| AutoError::not_modelled("Range.Interior.Color", "dc-oxh8w.2"))?;
        self.paint_put_color(target, call, paint)
    }

    /// Put a BGR colour on a chart paint; out of range or fractional is 1004.
    pub(super) fn paint_put_color(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        paint: Paint,
    ) -> Reply {
        let value = match &call.args[..] {
            [v] => v,
            _ => return Err(geometry::bad_count()),
        };
        let number = super::report_draw::number(value)?;
        if !number.is_finite() || number.fract() != 0.0 || !(0.0..=16_777_215.0).contains(&number) {
            return Err(AutoError::excel(
                1004,
                "Unable to set the Color property of the Interior class",
            ));
        }
        let bgr = number as u32;
        let fill = format!(
            "{:02X}{:02X}{:02X}",
            bgr & 0xFF,
            (bgr >> 8) & 0xFF,
            (bgr >> 16) & 0xFF
        );
        let (_, sheet, _) = Self::report_key(target)?;
        let part = Self::chart_token(target)?;
        match paint {
            Paint::Series(_) => {
                let (plot, series) = self.series_coords(target)?;
                self.command(call, |s| {
                    Ok(WorkbookCommand::ChartSeriesStyle {
                        sheet,
                        revision: s.host().revision().get(),
                        part: part.clone(),
                        plot,
                        series,
                        fill: Some(fill.clone()),
                    })
                })
            }
            Paint::Point(key, point) => self.change_chart(target, call, |chart| {
                super::chart_points::paint_point(chart, key, point, &fill)
            }),
            Paint::Area | Paint::Plot => self.command(call, |s| {
                Ok(WorkbookCommand::ChartAreaStyle {
                    sheet,
                    revision: s.host().revision().get(),
                    part: part.clone(),
                    plot_area: paint == Paint::Plot,
                    fill: Some(fill.clone()),
                })
            }),
        }
    }
}

/// `XlLineStyle` values a chart outline takes, with the `a:prstDash` each draws as. `None` is no outline; the dash
/// presets are an assumption until Excel's answers are recorded (dc-oxh8w.67).
const LINE_STYLES: [(i32, Option<&str>); 6] = [
    (1, Some("solid")),
    (-4115, Some("dash")),
    (-4118, Some("sysDot")),
    (4, Some("dashDot")),
    (5, Some("lgDashDotDot")),
    (-4142, None),
];
/// `XlBorderWeight` values with the `a:ln w` (EMU) each writes: hairline 0.25 pt, thin 0.75 pt, medium 1.5 pt, thick 2.25 pt.
const WEIGHTS: [(i32, u32); 4] = [(1, 3175), (2, 9525), (-4138, 19050), (4, 38100)];
/// What a chart outline reads as when the file states nothing: the default style's light grey, thin, continuous line.
const DEFAULT_BORDER_COLOR: &str = "D9D9D9";

impl WorkbookAutomation {
    /// `ChartArea.Border` and `PlotArea.Border`.
    pub(super) fn area_border(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let part = Self::chart_token(target)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        let plot = matches!(
            target.key,
            ObjectKey::Report {
                item: ReportItem::PlotArea(_),
                ..
            }
        );
        Ok(report(
            workbook,
            sheet,
            "Border",
            ReportItem::ChartBorder(part, plot),
        ))
    }

    /// `Series.Border`: the outline of the series (a bar's border, a line's line).
    pub(super) fn series_border(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.series_at(target)?;
        let part = Self::chart_token(target)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        Ok(report(
            workbook,
            sheet,
            "Border",
            ReportItem::SeriesBorder(part, Self::held_series(target)?),
        ))
    }

    /// The outline a `Border` object of a chart denotes, as the file states it.
    fn border_state(&self, target: &ObjectRef) -> Result<calc_doc_model::ChartBorder, AutoError> {
        match &target.key {
            ObjectKey::Report { item: ReportItem::ChartElement(..), .. } => self.element_border(target),
            ObjectKey::Report {
                item: ReportItem::ChartBorder(_, plot),
                ..
            } => {
                let plot = *plot;
                self.real_chart(target, |c| {
                    if plot {
                        c.plot_border.clone()
                    } else {
                        c.area_border.clone()
                    }
                })
            }
            ObjectKey::Report {
                item: ReportItem::SeriesBorder(..),
                ..
            } => {
                let (place, _) = self.series_at(target)?;
                self.real_chart(target, |c| {
                    c.plots
                        .iter()
                        .flat_map(|p| p.series.iter())
                        .nth(place)
                        .map(|s| s.line.clone())
                })?
                .ok_or_else(|| AutoError::excel(424, "Object required"))
            }
            ObjectKey::Report { item: ReportItem::ChartPaint(_, Paint::Point(key, point), _), .. } => {
                let (key, point) = (*key, *point);
                self.real_chart(target, |chart| {
                    let place = Self::series_place(chart, key)?;
                    let series = chart.plots.iter().flat_map(|plot| &plot.series).nth(place).ok_or_else(|| AutoError::excel(424, "Object required"))?;
                    let own = series.points.iter().find(|(at, _)| *at == point).map(|(_, paint)| calc_doc_model::ChartBorder {
                        none: paint.no_line, color: paint.line.clone(), dash: paint.dash.clone(), width: paint.width,
                    });
                    Ok(own.filter(|own| *own != Default::default()).unwrap_or_else(|| series.line.clone()))
                })?
            }
            _ => Err(geometry::type_mismatch()),
        }
    }

    pub(super) fn chart_border_get(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        if let Some(answer) = self.unstated_line(target, &call.member.name)? {
            return Ok(answer);
        }
        let border = self.border_state(target)?;
        let group = matches!(Self::element_of(target), Some(calc_object_model::ChartElement::Group(..)));
        let series = matches!(
            target.key,
            ObjectKey::Report {
                item: ReportItem::SeriesBorder(..) | ReportItem::ChartPaint(_, Paint::Point(..), _),
                ..
            }
        );
        // A series that states nothing draws in Excel's automatic style, which differs by chart type: its answers wait
        // for Excel's (dc-yship).
        let unstated = |what: &str| {
            AutoError::not_modelled(
                format!("{what} of a series outline the file does not state"),
                "dc-yship",
            )
        };
        match call.member.name.as_str() {
            "LineStyle" => {
                if border.none {
                    return Ok(AutoValue::I4(-4142));
                }
                if series && border == calc_doc_model::ChartBorder::default() {
                    return Ok(AutoValue::I4(-4105));
                }
                // Excel writes the dashes of leader lines long.
                let code = border.dash.as_deref().map(|dash| if dash == "lgDash" { "dash" } else { dash }).map_or(Some(1), |d| {
                    LINE_STYLES
                        .iter()
                        .find(|(_, p)| *p == Some(d))
                        .map(|(c, _)| *c)
                });
                code.map(AutoValue::I4).ok_or_else(|| {
                    AutoError::not_modelled("Border.LineStyle of this dash", "dc-yship")
                })
            }
            "Weight" => {
                // A point of a line is as thick as the line (Excel 16.0.20729).
                let point = matches!(Self::chart_paint_of(target), Some((Paint::Point(..), _)));
                let width = border.width.unwrap_or(if point && self.is_line(target)? { 38100 } else { 9525 });
                let pick = WEIGHTS
                    .iter()
                    .min_by_key(|(_, w)| w.abs_diff(width))
                    .map_or(2, |(c, _)| *c);
                Ok(AutoValue::I4(pick))
            }
            "Color" | "ColorIndex" if group && border.none => Ok(AutoValue::I4(if call.member.name == "Color" { -2 } else { -4142 })),
            "Color" if group && border.color.is_none() => Ok(AutoValue::I4(0)),
            "Color" | "ColorIndex" => {
                if call.member.name == "ColorIndex" && !border.none && border.color.is_none() {
                    return Ok(AutoValue::I4(-4105));
                }
                if series && border.color.is_none() {
                    if let Some((paint @ Paint::Point(..), _)) = Self::chart_paint_of(target) {
                        return if self.is_line(target)? { self.paint_color(target, call, paint) } else { Ok(AutoValue::I4(-2)) };
                    }
                    return Err(unstated("Border.Color"));
                }
                let shown = self.chart_shows(target, border.color.as_deref().unwrap_or(DEFAULT_BORDER_COLOR))?
                    .ok_or_else(|| AutoError::excel(424, "Object required"))?;
                if call.member.name == "Color" {
                    return Ok(AutoValue::I4(shown));
                }
                let bgr = shown as u32;
                Ok(AutoValue::I4(palette_index(&format!("{:02X}{:02X}{:02X}", bgr & 0xFF, (bgr >> 8) & 0xFF, bgr >> 16))?))
            }
            _ => Err(geometry::type_mismatch()),
        }
    }

    pub(super) fn chart_border_put(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let member = call.member.name.as_str();
        let [value] = &call.args[..] else {
            return Err(geometry::bad_count());
        };
        let number = super::report_draw::number(value).map_err(|_| {
            AutoError::excel(1004, "Unable to set the property of the Border class")
        })?;
        let bad = || {
            AutoError::excel(
                1004,
                format!("Unable to set the {member} property of the Border class"),
            )
        };
        if !number.is_finite() || number.fract() != 0.0 || number.abs() > f64::from(i32::MAX) {
            return Err(bad());
        }
        let number = number as i32;
        let mut border = self.border_state(target)?;
        let group = matches!(Self::element_of(target), Some(calc_object_model::ChartElement::Group(..)));
        match member {
            "LineStyle" => match LINE_STYLES
                .iter()
                .find(|(c, _)| *c == number)
                .ok_or_else(bad)?
                .1
            {
                None => border.none = true,
                Some(dash) => {
                    border.none = false;
                    border.dash = Some(dash.to_owned());
                    if !group {
                        border.color.get_or_insert_with(|| DEFAULT_BORDER_COLOR.to_owned());
                    }
                }
            },
            "Weight" => {
                border.width = Some(
                    WEIGHTS
                        .iter()
                        .find(|(c, _)| *c == number)
                        .ok_or_else(bad)?
                        .1,
                );
                if border.none {
                    border.none = false;
                    if !group {
                        border.color.get_or_insert_with(|| DEFAULT_BORDER_COLOR.to_owned());
                    }
                }
            }
            "ColorIndex" => {
                // 1..=56 index the default palette; xlColorIndexAutomatic (-4105) is the automatic colour.
                if number == -4105 {
                    border.none = false;
                    border.color = None;
                } else {
                    let rgb = usize::try_from(number - 1)
                        .ok()
                        .and_then(|i| calc_func::DEFAULT_PALETTE.get(i))
                        .ok_or_else(bad)?;
                    border.none = false;
                    border.color = Some(rgb.trim_start_matches('#').to_ascii_uppercase());
                }
            }
            _ => {
                if !(0..=0xFF_FF_FF).contains(&number) {
                    return Err(bad());
                }
                border.none = false;
                border.color = Some(format!(
                    "{:02X}{:02X}{:02X}",
                    number & 0xFF,
                    (number >> 8) & 0xFF,
                    (number >> 16) & 0xFF
                ));
            }
        }
        self.put_border(target, call, border)
    }

    /// Gives the outline a `Border` object of a chart denotes this look.
    fn put_border(&self, target: &ObjectRef, call: &Call<'_>, border: calc_doc_model::ChartBorder) -> Reply {
        if matches!(target.key, ObjectKey::Report { item: ReportItem::ChartElement(..), .. }) {
            return self.put_element_border(target, call, border);
        }
        if let Some((Paint::Point(key, point), _)) = Self::chart_paint_of(target) {
            return self.change_chart(target, call, |chart| {
                let points = &mut super::chart_groups::series_mut(chart, key)?.points;
                if !points.iter().any(|(at, _)| *at == point) {
                    points.push((point, Default::default()));
                    points.sort_by_key(|(at, _)| *at);
                }
                let paint = &mut points.iter_mut().find(|(at, _)| *at == point).expect("put there above").1;
                (paint.no_line, paint.line, paint.dash, paint.width) = (border.none, border.color.clone(), border.dash.clone(), border.width);
                Ok(())
            });
        }
        let part = Self::chart_token(target)?;
        let (_, sheet, _) = Self::report_key(target)?;
        if matches!(
            target.key,
            ObjectKey::Report {
                item: ReportItem::SeriesBorder(..),
                ..
            }
        ) {
            let (plot, series) = self.series_coords(target)?;
            return self.command(call, |s| {
                Ok(WorkbookCommand::ChartSeriesBorder {
                    sheet,
                    revision: s.host().revision().get(),
                    part: part.clone(),
                    plot,
                    series,
                    border: border.clone(),
                })
            });
        }
        let plot = matches!(
            &target.key,
            ObjectKey::Report {
                item: ReportItem::ChartBorder(_, true),
                ..
            }
        );
        self.command(call, |s| {
            Ok(WorkbookCommand::ChartAreaBorder {
                sheet,
                revision: s.host().revision().get(),
                part: part.clone(),
                plot_area: plot,
                border: border.clone(),
            })
        })
    }
}
