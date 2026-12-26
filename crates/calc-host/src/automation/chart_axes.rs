//! Chart axes of a macro (dc-oxh8w.11): `Chart.Axes(Type)` and the scale members of `Axis`
//! (`MinimumScale`, `MaximumScale`, `MajorUnit`, their `...IsAuto` switches and `ReversePlotOrder`).
//! Writes go through `WorkbookCommand::ChartAxis`, the chart axis dialog's command, so the retained
//! chart writer saves them. Reading a scale that is automatic returns the renderer's computed scale (dc-oxh8w.13).
//! Titles and formats are in dc-oxh8w.12; tick marks, crossings, time and display units in `axis_details.rs`.

use super::report::report;
use super::report_draw::number;
use super::*;
use crate::WorkbookCommand;
use calc_doc_model::{Chart, ChartAxis};
use calc_object_model::ReportItem;

const AXES: &str = "dc-oxh8w.3";

fn has_axis_indices(args: &[AutoValue]) -> Result<(u8, usize), AutoError> {
    let failed = AutoError::Status(0x8000_4005_u32 as i32);
    if args.len() > 2 {
        return Err(geometry::bad_count());
    }
    let kind = match args.first() {
        None | Some(AutoValue::Missing) => return Err(failed),
        Some(kind) => geometry::integer(kind)?,
    };
    let group = match args.get(1) {
        None | Some(AutoValue::Missing) => 1,
        Some(group) => geometry::integer(group)?,
    };
    if !(1..=3).contains(&kind) || !(1..=2).contains(&group) {
        return Err(failed);
    }
    Ok((kind as u8, group as usize))
}

#[derive(Clone, Copy)]
enum Scale {
    Minimum,
    Maximum,
    Unit,
}

impl Scale {
    fn name(self) -> &'static str {
        match self {
            Scale::Minimum => "MinimumScale",
            Scale::Maximum => "MaximumScale",
            Scale::Unit => "MajorUnit",
        }
    }
}

/// The kind of an axis of the secondary group is its `XlAxisType` and this.
pub(super) const SECONDARY: u8 = 10;

/// The axis of a chart for `Axes(kind)`: by axis kind, not by place in the XML. A scatter chart's
/// xlCategory is its horizontal value axis and xlValue the vertical one.
fn axis_id(c: &Chart, kind: u8) -> Option<u32> {
    let (kind, secondary) = (kind % SECONDARY, kind >= SECONDARY);
    if secondary && let Some(groups) = combination_axis_groups(c) {
        return groups[1].get(usize::from(kind).checked_sub(1)?).map(|axis| axis.id);
    }
    let plot = match c.plots.iter().find(|plot| crate::on_secondary(c, plot) == secondary) {
        None if !secondary => c.plots.first()?,
        plot => plot?,
    };
    let mine: Vec<&ChartAxis> = plot.axis_ids.iter().filter_map(|id| c.axes.iter().find(|a| a.id == *id)).collect();
    if plot.kind == "scatterChart" && kind != 3 {
        let horizontal = |a: &&ChartAxis| matches!(a.position.as_deref(), Some("b" | "t"));
        let found = mine.iter().find(|a| (kind == 1) == horizontal(a) && a.kind == "valAx");
        return found.or_else(|| mine.get(usize::from(kind) - 1)).map(|axis| axis.id);
    }
    let wanted = |a: &&&ChartAxis| match kind {
        1 => matches!(a.kind.as_str(), "catAx" | "dateAx"),
        2 => a.kind == "valAx",
        _ => a.kind == "serAx",
    };
    mine.iter().find(wanted).map(|axis| axis.id)
}

pub(super) fn axis_of(c: &Chart, kind: u8) -> Option<&ChartAxis> {
    let id = axis_id(c, kind)?;
    c.axes.iter().find(|axis| axis.id == id)
}

pub(super) fn axis_mut(c: &mut Chart, kind: u8) -> Option<&mut ChartAxis> {
    let id = axis_id(c, kind)?;
    c.axes.iter_mut().find(|axis| axis.id == id)
}

/// Excel's saved UI28 combinations have reciprocal category/value pairs at the left and right.
/// Each plot names its pair, and the order of the plots varies independently of the axis group.
fn combination_axis_groups(chart: &Chart) -> Option<[[&ChartAxis; 2]; 2]> {
    if chart.axes.len() != 4 {
        return None;
    }
    let pair = |side| {
        let value = chart.axes.iter().find(|axis| {
            axis.kind == "valAx" && axis.position.as_deref() == Some(side)
        })?;
        let cat_positions: &[&str] = if side == "r" { &["b", "t"] } else { &["b"] };
        let category = chart.axes.iter().find(|axis| {
            matches!(axis.kind.as_str(), "catAx" | "dateAx")
                && axis
                    .position
                    .as_deref()
                    .is_some_and(|p| cat_positions.contains(&p))
                && axis.id != value.id
                && value.cross_axis == Some(axis.id)
                && axis.cross_axis == Some(value.id)
        })?;
        Some([category, value])
    };
    let groups = [pair("l")?, pair("r")?];
    if groups[0].iter().any(|axis| groups[1].iter().any(|other| axis.id == other.id)) {
        return None;
    }
    groups
        .iter()
        .all(|[category, value]| {
            chart.plots.iter().any(|plot| {
                plot.axis_ids.len() == 2
                    && plot.axis_ids.contains(&category.id)
                    && plot.axis_ids.contains(&value.id)
            })
        })
        .then_some(groups)
}

impl WorkbookAutomation {
    pub(super) fn axis_key(target: &ObjectRef) -> Result<u8, AutoError> {
        match &target.key {
            ObjectKey::Report {
                item:
                    ReportItem::Axis(_, kind)
                    | ReportItem::AxisTitle(_, kind)
                    | ReportItem::TickLabels(_, kind),
                ..
            } => Ok(*kind),
            _ => Err(geometry::type_mismatch()),
        }
    }

    pub(super) fn chart_has_axis(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (kind, group) = has_axis_indices(&call.args)?;
        let in_combination = |chart: &Chart| {
            if kind > 2 {
                return None;
            }
            let groups = combination_axis_groups(chart)?;
            Some(!groups[group - 1][kind as usize - 1].deleted)
        };
        if group == 1 {
            return self.real_chart(target, |chart| {
                AutoValue::Bool(in_combination(chart).unwrap_or_else(|| {
                    // A radar chart has no axis of categories to a macro (Excel 16.0.20729).
                    !(kind == 1 && chart.plots.first().is_some_and(|plot| plot.kind == "radarChart")) && axis_of(chart, kind).is_some_and(|axis| !axis.deleted)
                }))
            });
        }
        let present = self.real_chart(target, |chart| {
            if kind == 3 {
                return (!chart.plots.iter().any(|p| p.kind.contains("3D"))).then_some(false);
            }
            in_combination(chart).or_else(|| {
                (chart.drawing_id.is_some()
                    || chart.part.is_empty()
                    || chart.axes.iter().all(|axis| axis.deleted)
                    || chart.axes.len() <= 2)
                    .then_some(false)
            })
        })?;
        if let Some(present) = present {
            return Ok(AutoValue::Bool(present));
        }
        Err(AutoError::not_modelled(
            "Chart.HasAxis outside the primary axis group",
            AXES,
        ))
    }

    pub(super) fn chart_put_has_axis(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (rhs, index_args) = call.args.split_last().ok_or_else(geometry::bad_count)?;
        let (kind, group) = has_axis_indices(index_args)?;
        let visible = geometry::boolean(rhs)?;
        let (_, sheet, _) = Self::report_key(target)?;
        let part = Self::chart_token(target)?;
        let edit = self.real_chart(target, |chart| {
            if kind <= 2
                && let Some(groups) = combination_axis_groups(chart)
            {
                let axis = groups[group - 1][kind as usize - 1];
                let position = (group == 2
                    && kind == 1
                    && visible
                    && axis.position.as_deref() == Some("b"))
                .then(|| "t".to_owned());
                return Ok(Some((axis.id, position)));
            }
            if group == 1
                && let Some(axis) = axis_of(chart, kind)
            {
                return Ok(Some((axis.id, None)));
            }
            // Excel acknowledges the put when a two-dimensional bar/column plot has only its
            // primary axes. The secondary group stays absent (wh1, Excel 16.0.20625).
            if group == 2
                && kind <= 2
                && chart.axes.len() == 2
                && matches!(chart.plots.as_slice(), [plot] if plot.kind == "barChart" && plot.axis_ids.len() == 2)
            {
                return Ok(None);
            }
            Err(AutoError::not_modelled(
                "Chart.HasAxis put on an unmodelled axis or group",
                AXES,
            ))
        })??;
        let Some((axis, position)) = edit else {
            return Ok(AutoValue::Empty);
        };
        self.command(call, |s| {
            Ok(WorkbookCommand::ChartAxisVisible {
                sheet,
                revision: s.host().revision().get(),
                part: part.clone(),
                axis,
                visible,
                position: position.clone(),
            })
        })
    }

    /// `Chart.Axes(Type, AxisGroup)`: one axis, or without a Type the collection of them. Excel's error for a
    /// chart without that axis (a pie) is 1004.
    pub(super) fn chart_axes(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        let (part, (workbook, sheet, _)) = (Self::chart_token(target)?, Self::report_key(target)?);
        if call.arg(0).is_missing() {
            self.real_chart(target, |_| ())?;
            return Ok(report(workbook, sheet, "Axes", ReportItem::Axis(part, 0)));
        }
        let failed = || AutoError::excel(1004, "Unable to get the Axes property of the Chart class");
        let kind = geometry::integer(call.arg(0))?;
        let group = if call.arg(1).is_missing() { 1 } else { geometry::integer(call.arg(1))? };
        if !(1..=3).contains(&kind) || !(1..=2).contains(&group) {
            return Err(failed());
        }
        let kind = kind as u8 + if group == 2 { SECONDARY } else { 0 };
        if self.real_chart(target, |c| axis_of(c, kind).is_none_or(|axis| axis.deleted && group == 2))? {
            return Err(super::chart_elements::method_failed(call));
        }
        Ok(report(workbook, sheet, "Axis", ReportItem::Axis(part, kind)))
    }

    /// The axis a macro holds, as the chart stores it now.
    pub(super) fn axis_read<T>(
        &self,
        target: &ObjectRef,
        what: &str,
        read: impl Fn(&calc_doc_model::ChartAxis) -> T,
    ) -> Result<T, AutoError> {
        let kind = Self::axis_key(target)?;
        self.real_chart(target, |c| axis_of(c, kind).map(&read))?
            .ok_or_else(|| {
                AutoError::excel(
                    1004,
                    format!("Unable to get the {what} property of the Axis class"),
                )
            })
    }

    fn axis_value(&self, target: &ObjectRef, call: &Call<'_>, scale: Scale) -> Reply {
        no_args(call)?;
        let name = scale.name();
        let (kind, value) = self.axis_read(target, name, |a| {
            (
                a.kind.clone(),
                match scale {
                    Scale::Minimum => a.minimum.clone(),
                    Scale::Maximum => a.maximum.clone(),
                    Scale::Unit => a.major_unit.clone(),
                },
            )
        })?;
        if kind != "valAx" {
            return match (scale, self.shown_days(target)?) {
                (Scale::Minimum, Some((first, _))) => Ok(AutoValue::R8(value.and_then(|v| v.parse().ok()).unwrap_or(first))),
                (Scale::Maximum, Some((_, last))) => Ok(AutoValue::R8(value.and_then(|v| v.parse().ok()).unwrap_or(last))),
                _ => Err(super::chart_elements::method_failed(call)),
            };
        }
        match value.and_then(|v| v.parse::<f64>().ok()) {
            Some(v) => Ok(AutoValue::R8(v)),
            None => Ok(AutoValue::R8(self.computed_scale(target, scale)?)),
        }
    }

    /// The first and the last date of an axis that counts days; `None` for one of names.
    pub(super) fn shown_days(&self, target: &ObjectRef) -> Result<Option<(f64, f64)>, AutoError> {
        let (part, id) = (Self::chart_token(target)?, self.axis_read(target, "BaseUnit", |axis| axis.id)?);
        self.read_host(target, |session, sheet, _| {
            let view = session.host().chart_view_by_part(sheet, &part, true).ok_or_else(|| AutoError::excel(424, "Object required"))?;
            if !view.axes.iter().any(|axis| axis.id == id && axis.kind == "dateAx") {
                return Ok(None);
            }
            let dates = view.plots.iter().filter(|plot| plot.axis_ids.contains(&id)).flat_map(|plot| &plot.series).flat_map(|series| &series.categories)
                .filter_map(|name| name.as_ref()?.as_number());
            Ok(dates.fold(None, |held: Option<(f64, f64)>, date| Some(held.map_or((date, date), |(first, last)| (first.min(date), last.max(date))))))
        })
    }

    /// The renderer's scale for the axis: what Excel reads while a setting is automatic (dc-oxh8w.23).
    fn computed_scale(&self, target: &ObjectRef, scale: Scale) -> Result<f64, AutoError> {
        let (_, sheet, _) = Self::report_key(target)?;
        let part = Self::chart_token(target)?;
        let id = self.axis_read(target, scale.name(), |a| a.id)?;
        let computed = self.read_host(target, |s, _, _| {
            Ok(crate::chart::axis_scale(s.host(), sheet, &part, id))
        })?;
        let computed = computed.map_err(|e| {
            AutoError::excel(
                1004,
                format!(
                    "Unable to get the {} property of the Axis class ({e})",
                    scale.name()
                ),
            )
        })?;
        Ok(match scale {
            Scale::Minimum => computed.minimum,
            Scale::Maximum => computed.maximum,
            Scale::Unit => computed.step,
        })
    }

    fn axis_auto(&self, target: &ObjectRef, call: &Call<'_>, scale: Scale) -> Reply {
        no_args(call)?;
        let name = format!("{}IsAuto", scale.name());
        let (kind, value) = self.axis_read(target, &name, |a| {
            (
                a.kind.clone(),
                match scale {
                    Scale::Minimum => a.minimum.is_none(),
                    Scale::Maximum => a.maximum.is_none(),
                    Scale::Unit => a.major_unit.is_none(),
                },
            )
        })?;
        if kind != "valAx" {
            return Err(super::chart_elements::method_failed(call));
        }
        Ok(AutoValue::Bool(value))
    }

    /// Write one scale setting (`Some(number)` explicit, `None` automatic) and keep the others.
    fn axis_write(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        scale: Scale,
        value: Option<f64>,
    ) -> Reply {
        let (_, sheet, _) = Self::report_key(target)?;
        let part = Self::chart_token(target)?;
        let name = scale.name();
        let current = self.axis_read(target, name, |a| a.clone())?;
        if current.kind != "valAx" {
            return Err(super::chart_elements::method_failed(call));
        }
        let mut axis = current;
        let text = value.map(|v| v.to_string());
        match scale {
            Scale::Minimum => axis.minimum = text,
            Scale::Maximum => axis.maximum = text,
            Scale::Unit => axis.major_unit = text,
        }
        self.axis_command(target, call, sheet, &part, axis)
    }

    fn axis_command(
        &self,
        _target: &ObjectRef,
        call: &Call<'_>,
        sheet: SheetId,
        part: &str,
        axis: calc_doc_model::ChartAxis,
    ) -> Reply {
        self.command(call, |s| {
            Ok(WorkbookCommand::ChartAxis {
                sheet,
                revision: s.host().revision().get(),
                part: part.to_owned(),
                axis: axis.id,
                minimum: axis.minimum.clone(),
                maximum: axis.maximum.clone(),
                major_unit: axis.major_unit.clone(),
                reversed: axis.reversed,
            })
        })
    }

    fn axis_put_value(&self, target: &ObjectRef, call: &Call<'_>, scale: Scale) -> Reply {
        let v = number(one_arg(call)?)?;
        if !v.is_finite() || (matches!(scale, Scale::Unit) && v <= 0.0) {
            return Err(AutoError::excel(
                1004,
                "Unable to set the property of the Axis class",
            ));
        }
        self.axis_write(target, call, scale, Some(v))
    }

    fn axis_put_auto(&self, target: &ObjectRef, call: &Call<'_>, scale: Scale) -> Reply {
        if geometry::boolean(one_arg(call)?)? {
            return self.axis_write(target, call, scale, None);
        }
        // False from automatic freezes the scale the chart shows now.
        let (kind, auto) = self.axis_read(target, scale.name(), |a| {
            (
                a.kind.clone(),
                match scale {
                    Scale::Minimum => a.minimum.is_none(),
                    Scale::Maximum => a.maximum.is_none(),
                    Scale::Unit => a.major_unit.is_none(),
                },
            )
        })?;
        if kind != "valAx" {
            return Err(AutoError::excel(
                1004,
                format!(
                    "Unable to set the {}IsAuto property of the Axis class",
                    scale.name()
                ),
            ));
        }
        if auto {
            let current = self.computed_scale(target, scale)?;
            return self.axis_write(target, call, scale, Some(current));
        }
        Ok(AutoValue::Empty)
    }

    pub(super) fn axis_min(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.axis_value(t, c, Scale::Minimum)
    }
    pub(super) fn axis_max(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.axis_value(t, c, Scale::Maximum)
    }
    pub(super) fn axis_unit(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.axis_value(t, c, Scale::Unit)
    }
    pub(super) fn axis_put_min(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.axis_put_value(t, c, Scale::Minimum)
    }
    pub(super) fn axis_put_max(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.axis_put_value(t, c, Scale::Maximum)
    }
    pub(super) fn axis_put_unit(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.axis_put_value(t, c, Scale::Unit)
    }
    pub(super) fn axis_min_auto(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.axis_auto(t, c, Scale::Minimum)
    }
    pub(super) fn axis_max_auto(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.axis_auto(t, c, Scale::Maximum)
    }
    pub(super) fn axis_unit_auto(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.axis_auto(t, c, Scale::Unit)
    }
    pub(super) fn axis_put_min_auto(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.axis_put_auto(t, c, Scale::Minimum)
    }
    pub(super) fn axis_put_max_auto(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.axis_put_auto(t, c, Scale::Maximum)
    }
    pub(super) fn axis_put_unit_auto(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.axis_put_auto(t, c, Scale::Unit)
    }

    pub(super) fn axis_reversed(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(AutoValue::Bool(self.axis_read(
            target,
            "ReversePlotOrder",
            |a| a.reversed,
        )?))
    }
    pub(super) fn axis_put_reversed(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let on = geometry::boolean(one_arg(call)?)?;
        let (_, sheet, _) = Self::report_key(target)?;
        let part = Self::chart_token(target)?;
        let mut axis = self.axis_read(target, "ReversePlotOrder", |a| a.clone())?;
        axis.reversed = on;
        self.axis_command(target, call, sheet, &part, axis)
    }
    /// `Axis.Type`: xlCategory (1) or xlValue (2).
    pub(super) fn axis_type(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(AutoValue::I4(i32::from(Self::axis_key(target)? % SECONDARY)))
    }

    // --- titles and tick labels (dc-oxh8w.12) ---------------------------------------------------

    fn axis_labels(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        title: Option<Option<String>>,
        format: Option<Option<String>>,
    ) -> Reply {
        let (_, sheet, _) = Self::report_key(target)?;
        let part = Self::chart_token(target)?;
        let id = self.axis_read(target, "Title", |a| a.id)?;
        self.command(call, |s| {
            Ok(WorkbookCommand::ChartAxisLabels {
                sheet,
                revision: s.host().revision().get(),
                part: part.clone(),
                axis: id,
                set_title: title.is_some(),
                title: title.clone().flatten(),
                set_number_format: format.is_some(),
                number_format: format.clone().flatten(),
            })
        })
    }

    pub(super) fn axis_has_title(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(AutoValue::Bool(self.axis_read(
            target,
            "HasTitle",
            |a| a.title.is_some(),
        )?))
    }
    pub(super) fn axis_put_has_title(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let on = geometry::boolean(one_arg(call)?)?;
        let has = self.axis_read(target, "HasTitle", |a| a.title.is_some())?;
        if on == has {
            return Ok(AutoValue::Empty);
        }
        self.axis_labels(
            target,
            call,
            Some(on.then(|| "Axis Title".to_owned())),
            None,
        )?;
        self.dress(target, call)
    }
    pub(super) fn axis_title(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        if !self.axis_read(target, "AxisTitle", |a| a.title.is_some())? {
            return Err(AutoError::excel(-2147024809, "This object has no title."));
        }
        let part = Self::chart_token(target)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        Ok(report(
            workbook,
            sheet,
            "AxisTitle",
            ReportItem::AxisTitle(part, Self::axis_key(target)?),
        ))
    }
    pub(super) fn axis_title_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (_, sheet, _) = Self::report_key(target)?;
        let axis = self.axis_read(target, "Text", Clone::clone)?;
        // The cell it shows may say something else by now.
        let shown = self.read_host(target, |s, _, _| Ok(s.host().shown_axis_title(sheet, &axis)))?;
        match shown {
            Some(t) => Ok(AutoValue::text(&t)),
            None => Err(AutoError::excel(-2147024809, "This object has no title.")),
        }
    }
    pub(super) fn axis_title_put_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let text = super::report::text_arg(one_arg(call)?)?;
        if self.axis_read(target, "Text", |a| a.title.is_none())? {
            return Err(AutoError::excel(-2147024809, "This object has no title."));
        }
        if text.chars().count() > 255 {
            return Err(AutoError::excel(
                -2147467259,
                "Method 'Text' of object 'AxisTitle' failed",
            ));
        }
        // As for the title of the chart.
        if text.starts_with('=') {
            if self.link_title(target, call, &text).is_ok() {
                return Ok(AutoValue::Empty);
            }
            return self.axis_labels(target, call, Some(Some(String::new())), None);
        }
        self.axis_labels(target, call, Some(Some(text)), None)
    }
    pub(super) fn axis_tick_labels(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let part = Self::chart_token(target)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        Ok(report(
            workbook,
            sheet,
            "TickLabels",
            ReportItem::TickLabels(part, Self::axis_key(target)?),
        ))
    }
    pub(super) fn tick_number_format(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let code = self.axis_read(target, "NumberFormat", |a| a.number_format.clone())?;
        Ok(AutoValue::text(code.as_deref().unwrap_or("General")))
    }
    pub(super) fn tick_number_format_linked(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(AutoValue::Bool(self.axis_read(
            target,
            "NumberFormatLinked",
            |a| a.number_format.is_none(),
        )?))
    }
    pub(super) fn tick_put_number_format(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let code = super::report::text_arg(one_arg(call)?)?;
        // Excel refuses a code it cannot use: the number format engine must be able to apply it.
        let part = Self::chart_token(target)?;
        let usable = self.read_host(target, |s, sheet, _| {
            let view = s.host().chart_view_by_part(sheet, &part, false);
            Ok(view.is_some_and(|c| {
                !code.is_empty()
                    && code.chars().count() <= 255
                    && calc_func::cell_text(
                        &c.format_profile,
                        c.date_system,
                        &calc_value::CalcValue::number(1.0),
                        &code,
                    )
                    .is_ok()
            }))
        })?;
        if !usable {
            return Err(AutoError::excel(
                1004,
                "Unable to set the NumberFormat property of the TickLabels class",
            ));
        }
        // A code put states it: the labels no longer follow the source cells, "General" included.
        self.axis_labels(target, call, None, Some(Some(code)))
    }
    pub(super) fn tick_put_number_format_linked(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
    ) -> Reply {
        let on = geometry::boolean(one_arg(call)?)?;
        let linked = self.axis_read(target, "NumberFormatLinked", |a| a.number_format.is_none())?;
        if on == linked {
            return Ok(AutoValue::Empty);
        }
        if on {
            return self.axis_labels(target, call, None, Some(None));
        }
        // Unlinked, the labels keep the format they show now: General when the source gave none.
        self.axis_labels(target, call, None, Some(Some("General".to_owned())))
    }
}

/// The one value of a property put: any other count is an argument error.
fn one_arg<'a>(call: &'a Call<'_>) -> Result<&'a AutoValue, AutoError> {
    match &call.args[..] {
        [v] => Ok(v),
        _ => Err(geometry::bad_count()),
    }
}
