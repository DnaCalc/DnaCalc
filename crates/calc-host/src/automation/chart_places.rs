//! Where the title, the titles of the axes, the legend and the plot area of a chart stand (dc-3zb90): `Left`, `Top`,
//! `Width`, `Height`, `InsideLeft` and the rest, in points from the chart's corner, and `Position` for a place that is
//! automatic or chosen. The automatic places are those of the installed drawing ([`crate::chart::set_chart_measurer`]).
//! Not compared with Excel yet.
use super::chart_parts::one;
use super::ownership::class_name;
use super::report_draw::number;
use super::*;
use InvokeKind::{Get, Put};
use calc_doc_model::{ChartEdge, ChartPlace};
use calc_object_model::ReportItem;

const PLACES: &str = "dc-3zb90";
const PIXEL: f64 = 0.75;

impl WorkbookAutomation {
    pub(super) fn register_chart_places(handlers: &mut Handlers<Self>) {
        for class in ["ChartTitle", "AxisTitle", "Legend", "PlotArea"] {
            for member in ["Left", "Top", "Width", "Height"] {
                handlers.on(class, member, Get, Self::part_place);
            }
            for member in ["Left", "Top"] {
                handlers.on(class, member, Put, Self::put_part_place);
            }
        }
        for member in ["Left", "Top", "Width", "Height"] {
            handlers.on("Axis", member, Get, Self::axis_place);
            for class in ["Point", "DataLabel", "LegendEntry", "LegendKey"] {
                handlers.on(class, member, Get, Self::part_place);
            }
        }
        for member in ["Left", "Top"] {
            handlers.on("DataLabel", member, Put, Self::move_label);
        }
        for class in ["Legend", "PlotArea"] {
            for member in ["Width", "Height"] {
                handlers.on(class, member, Put, Self::put_part_place);
            }
        }
        for member in ["InsideLeft", "InsideTop", "InsideWidth", "InsideHeight"] {
            handlers.on("PlotArea", member, Get, Self::part_place);
            handlers.on("PlotArea", member, Put, Self::put_part_place);
        }
        handlers.on("Point", "PieSliceLocation", InvokeKind::Method, Self::slice_place);
        // xlChartElementPositionAutomatic and Custom
        for class in ["ChartTitle", "AxisTitle", "PlotArea"] {
            handlers.on(class, "Position", Get, |m, t, c| {
                no_args(c)?;
                let target = m.placed_part(t)?;
                m.real_chart(t, |chart| AutoValue::I4(if chart.element_place.contains_key(&target) { -4114 } else { -4105 }))
            });
            handlers.on(class, "Position", Put, |m, t, c| {
                let target = m.placed_part(t)?;
                match geometry::integer(one(c)?)? {
                    -4105 => m.change_chart(t, c, |chart| {
                        chart.element_place.remove(&target);
                        Ok(())
                    }),
                    // Where it stands now.
                    -4114 => m.move_part(t, c, None),
                    _ => Err(AutoError::excel(1004, format!("Unable to set the Position property of the {} class", class_name(t)))),
                }
            });
        }
        for member in ["Left", "Top", "Width", "Height"] {
            handlers.on("ChartArea", member, Get, |m, t, c| {
                no_args(c)?;
                let [width, height] = m.chart_size(t)?;
                Ok(AutoValue::R8(match c.member.name.as_str() { "Width" => width, "Height" => height, _ => 0. }))
            });
        }
        for member in ["Width", "Height"] {
            handlers.on("ChartArea", member, Put, |m, t, c| {
                let (part, (workbook, sheet, _)) = (Self::chart_token(t)?, Self::report_key(t)?);
                let frame = object("ChartObject", ObjectKey::Report { workbook, sheet, item: ReportItem::ChartObject(part) });
                m.invoke_named(&frame, &c.member.name, Put, &[one(c)?.clone()])
            });
        }
    }

    /// Where a point's mark or label stands is known by the place of its series among those of the plots.
    fn point_part(&self, target: &ObjectRef) -> Result<Option<String>, AutoError> {
        let ObjectKey::Report { item, .. } = &target.key else { return Ok(None) };
        if class_name(target) == "LegendKey" {
            return self.key_number(target).map(|number| Some(format!("legend-key:{number}")));
        }
        if let ReportItem::LegendEntry(_, number) = item {
            return Ok(Some(format!("legend-entry:{number}")));
        }
        let (kind, point) = match item {
            ReportItem::Point(_, _, point) => ("mark", *point),
            ReportItem::DataLabel(_, _, point) => ("label", *point),
            _ => return Ok(None),
        };
        let (series, _) = self.series_at(target)?;
        Ok(Some(format!("{kind}:{series}:{point}")))
    }

    /// Moves a point's label, which the file keeps as a distance from the place it has by itself.
    fn move_label(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let value = number(one(call)?)?;
        let part = self.point_part(target)?.ok_or_else(geometry::type_mismatch)?;
        let place = self.part_box(target, call, &part)?;
        let side = Self::side_of(&call.member.name);
        let whole = self.chart_size(target)?[side % 2];
        if !value.is_finite() {
            return Err(AutoError::excel(1004, format!("Unable to set the {} property of the {} class", call.member.name, class_name(target))));
        }
        let by = (value.clamp(0., (whole - place[side + 2]).max(0.)) - place[side]) / whole.max(1.);
        self.labels_edit(target, call, |label| {
            let moved = label.moved.get_or_insert_with(|| ("0".into(), "0".into()));
            let held = if side == 0 { &mut moved.0 } else { &mut moved.1 };
            *held = (held.parse::<f64>().unwrap_or(0.) + by).to_string();
        })
    }

    /// An axis takes the room beside the plot, its numbers or names included.
    fn axis_place(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let side = self.axis_read(target, &call.member.name, |axis| axis.position.clone())?;
        let ([left, top, width, height], [x, y, w, h]) = (self.part_box(target, call, "plot")?, self.part_box(target, call, "plot-inside")?);
        let place = match side.as_deref() {
            Some("l") => [left, y, x - left, h],
            Some("r") => [x + w, y, left + width - x - w, h],
            Some("t") => [x, top, w, y - top],
            _ => [x, y + h, w, top + height - y - h],
        };
        Ok(AutoValue::R8(place[Self::side_of(&call.member.name)]))
    }

    /// The name of a part of a chart in [`calc_doc_model::Chart::element_place`]; fails where the part is not there.
    fn placed_part(&self, target: &ObjectRef) -> Result<String, AutoError> {
        if class_name(target) == "PlotArea" {
            return Ok("plot".into());
        }
        if let Some(part) = self.point_part(target)? {
            return Ok(part);
        }
        self.element_shown(target)?;
        let element = Self::element_of(target).ok_or_else(geometry::type_mismatch)?;
        self.real_chart(target, |chart| super::chart_elements::text_key(chart, element))?.ok_or_else(geometry::type_mismatch)
    }

    /// The width and the height of a chart, in points.
    fn chart_size(&self, target: &ObjectRef) -> Result<[f64; 2], AutoError> {
        let part = Self::chart_token(target)?;
        self.read_host(target, |session, sheet, _| Self::chart_rectangle(session, sheet, &part)).map(|[_, _, width, height]| [width, height])
    }

    /// Where a part stands in points: left, top, width and height.
    fn part_box(&self, target: &ObjectRef, call: &Call<'_>, part: &str) -> Result<[f64; 4], AutoError> {
        let mut place = self.part_drawn(target, call, part)?;
        // The box of a label stands three points beside its text, and one and a half above and below.
        if part.starts_with("label:") {
            place = [place[0] - 4., place[1] - 2., place[2] + 8., place[3] + 4.];
        }
        Ok(place.map(|pixels| (pixels * PIXEL * 1e6).round() / 1e6))
    }

    /// What the drawing says of a part of the chart, in its pixels.
    fn part_drawn(&self, target: &ObjectRef, call: &Call<'_>, part: &str) -> Result<[f64; 4], AutoError> {
        let chart = Self::chart_token(target)?;
        let measure = crate::chart::chart_measurer()
            .ok_or_else(|| AutoError::not_modelled(format!("{} without an installed drawing of charts", call.label()), PLACES))?;
        let [width, height] = self.chart_size(target)?;
        let view = self.read_host(target, |session, sheet, _| {
            session.host().chart_view_by_part(sheet, &chart, false).ok_or_else(|| AutoError::excel(424, "Object required"))
        })?;
        let places = measure(&view, width / PIXEL, height / PIXEL, part.starts_with("mark:") || part.starts_with("label:"));
        places.get(part).copied()
            .ok_or_else(|| AutoError::not_modelled(format!("{} of a chart that is not drawn", call.label()), PLACES))
    }

    /// `Point.PieSliceLocation`: how far one of nine points of a slice stands from the left or the top of the chart.
    fn slice_place(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (along, index) = (geometry::integer(call.arg(0))?, if call.arg(1).is_missing() { 2 } else { geometry::integer(call.arg(1))? });
        let failed = || AutoError::excel(1004, "Application-defined or object-defined error");
        let ReportItem::Point(_, _, point) = (match &target.key { ObjectKey::Report { item, .. } => item, _ => return Err(failed()) }) else {
            return Err(failed());
        };
        let (series, _) = self.series_at(target)?;
        let (plot, _) = self.series_plot(target)?;
        if !self.real_chart(target, |chart| matches!(chart.plots[plot].kind.as_str(), "pieChart" | "doughnutChart" | "ofPieChart"))? || !matches!(along, 1 | 2) {
            return Err(failed());
        }
        // What stands in a column beside the pie is no slice (Excel 16.0.20729).
        let split = self.real_chart(target, |chart| chart.plots[plot].settings.get("ofPieType").is_some_and(|kind| kind == "bar") && chart.plots[plot].kind == "ofPieChart")?;
        if split && self.second_points(target, plot)?.contains(&(*point as usize)) {
            return Err(AutoError::excel(5, "Invalid procedure call or argument"));
        }
        let [x, y, hole, radius] = self.part_drawn(target, call, &format!("slice:{series}:{point}"))?;
        let [start, sweep, ..] = self.part_drawn(target, call, &format!("slice-turn:{series}:{point}"))?;
        // The corners run from the outer one at the end of the slice back to its start, then along the inner side
        // (Excel 16.0.20729).
        let (turn, reach) = match index {
            1 => (1., radius),
            2 => (0.5, radius),
            3 => (0., radius),
            4 => (0., (radius + hole) / 2.),
            5 => (0., 0.),
            6 => (1., (radius + hole) / 2.),
            7 => (0., hole),
            8 => (0.5, hole),
            9 => (1., hole),
            _ => return Err(failed()),
        };
        let angle = start + turn * sweep;
        let place = if along == 1 { x + reach * libm::sin(angle) } else { y - reach * libm::cos(angle) };
        Ok(AutoValue::R8((place * PIXEL * 1e6).round() / 1e6))
    }

    fn part_place(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let part = self.placed_part(target)?;
        let side = call.member.name.strip_prefix("Inside");
        let place = self.part_box(target, call, if side.is_some() { "plot-inside" } else { &part })?;
        Ok(AutoValue::R8(place[Self::side_of(side.unwrap_or(&call.member.name))]))
    }

    fn side_of(name: &str) -> usize {
        ["Left", "Top", "Width", "Height"].iter().position(|side| *side == name).unwrap_or(0)
    }

    fn put_part_place(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let value = number(one(call)?)?;
        self.move_part(target, call, Some(value))
    }

    /// Puts a part where it stands now, with the side that the member names at `value`. It stays within the chart.
    fn move_part(&self, target: &ObjectRef, call: &Call<'_>, value: Option<f64>) -> Reply {
        let part = self.placed_part(target)?;
        let inside = call.member.name.strip_prefix("Inside");
        let mut place = self.part_box(target, call, if inside.is_some() { "plot-inside" } else { &part })?;
        let whole = self.chart_size(target)?;
        if let Some(value) = value {
            let side = Self::side_of(inside.unwrap_or(&call.member.name));
            let (whole, beside) = (whole[side % 2], if side < 2 { place[side + 2] } else { place[side - 2] });
            if !value.is_finite() || side > 1 && value <= 0. {
                return Err(AutoError::excel(1004, format!("Unable to set the {} property of the {} class", call.member.name, class_name(target))));
            }
            place[side] = value.clamp(0., (whole - beside).max(0.));
        }
        let share = |points: f64, whole: f64| (points / whole.max(1.)).to_string();
        let sized = matches!(part.as_str(), "plot" | "legend");
        let edge = |at: f64, whole: f64| Some(ChartEdge { at: share(at, whole), shifted: false });
        let place = ChartPlace {
            inner: inside.is_some(),
            x: edge(place[0], whole[0]),
            y: edge(place[1], whole[1]),
            width: sized.then(|| share(place[2], whole[0])),
            height: sized.then(|| share(place[3], whole[1])),
        };
        self.change_chart(target, call, |chart| {
            chart.element_place.insert(part.clone(), place.clone());
            Ok(())
        })
    }
}
