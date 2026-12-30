//! Data labels of a series (dc-oxh8w.18): `Series.HasDataLabels`, `Series.ApplyDataLabels` and `Series.DataLabels`
//! with the `DataLabels` members that say what a label shows and where it sits. Writes go through
//! `WorkbookCommand::ChartSeriesLabels`; the retained chart writer saves `c:dLbls`. Labels of single points
//! (`DataLabels(Index)`) and label text formatting are dc-oxh8w.29.

use super::report::report;
use super::*;
use crate::WorkbookCommand;
use calc_doc_model::ChartLabels;
use calc_object_model::ReportItem;

pub(super) const POINTS: &str = "dc-oxh8w.58";

/// `XlDataLabelPosition` and the `c:dLblPos` value it stands for.
const POSITIONS: [(i32, &str); 9] = [
    (-4108, "ctr"),
    (3, "inEnd"),
    (4, "inBase"),
    (2, "outEnd"),
    (5, "bestFit"),
    (-4131, "l"),
    (-4152, "r"),
    (0, "t"),
    (1, "b"),
];

pub(super) fn shows(labels: &ChartLabels) -> bool {
    labels.shows()
}

impl WorkbookAutomation {
    /// The labels a series shows (its own, else its plot's) and whether the series states its own, with the
    /// command's coordinates (plot position, series index).
    pub(super) fn labels_state(
        &self,
        target: &ObjectRef,
    ) -> Result<(Option<ChartLabels>, bool, bool, u32, u32), AutoError> {
        let (place, _) = self.series_at(target)?;
        self.real_chart(target, |c| {
            let mut at = place;
            for (plot_index, plot) in c.plots.iter().enumerate() {
                if at < plot.series.len() {
                    let s = &plot.series[at];
                    let plot_shows = plot.labels.as_ref().is_some_and(shows);
                    let effective = s.labels.clone().or_else(|| plot.labels.clone());
                    return Ok((
                        effective,
                        s.labels.is_some(),
                        plot_shows,
                        plot_index as u32,
                        s.index,
                    ));
                }
                at -= plot.series.len();
            }
            Err(AutoError::excel(424, "Object required"))
        })?
    }

    /// The command's coordinates of the series a report object denotes: plot position and series index.
    pub(super) fn series_coords(&self, target: &ObjectRef) -> Result<(u32, u32), AutoError> {
        let (_, _, _, plot, series) = self.labels_state(target)?;
        Ok((plot, series))
    }

    pub(super) fn labels_command(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        labels: Option<ChartLabels>,
    ) -> Reply {
        let (_, sheet, _) = Self::report_key(target)?;
        let part = Self::chart_token(target)?;
        let (_, _, _, plot, series) = self.labels_state(target)?;
        self.command(call, |s| {
            Ok(WorkbookCommand::ChartSeriesLabels {
                sheet,
                revision: s.host().revision().get(),
                part: part.clone(),
                plot,
                series,
                labels: labels.clone(),
            })
        })
    }

    /// Labels that show nothing: removed when the series follows a plot that shows none, else deleted for the series.
    fn no_labels(plot_shows: bool, keep: Option<&ChartLabels>) -> Option<ChartLabels> {
        plot_shows.then(|| ChartLabels {
            deleted: true,
            points: keep.map(|k| k.points.clone()).unwrap_or_default(),
            ..ChartLabels::default()
        })
    }

    pub(super) fn series_has_labels(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let (labels, ..) = self.labels_state(target)?;
        Ok(AutoValue::Bool(labels.as_ref().is_some_and(shows)))
    }

    pub(super) fn series_put_has_labels(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let on = geometry::boolean(one_value(call)?)?;
        let (labels, _, plot_shows, ..) = self.labels_state(target)?;
        let has = labels.as_ref().is_some_and(shows);
        if on == has {
            return Ok(AutoValue::Empty);
        }
        let next = if on {
            Some(ChartLabels {
                value: true,
                text: labels.as_ref().map(|l| l.text.clone()).unwrap_or_default(),
                points: labels.map(|l| l.points).unwrap_or_default(),
                ..ChartLabels::default()
            })
        } else {
            Self::no_labels(plot_shows, labels.as_ref())
        };
        self.labels_command(target, call, next)?;
        self.dress(target, call)
    }

    /// `Series.HasLeaderLines`: lines from labels that were moved to their points.
    pub(super) fn series_leader_lines(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (labels, ..) = self.labels_state(target)?;
        let held = labels.filter(shows);
        if call.member.invoke == InvokeKind::Get {
            no_args(call)?;
            // Without labels Excel answers True.
            return Ok(AutoValue::Bool(held.is_none_or(|labels| labels.leaders)));
        }
        let on = geometry::boolean(one_value(call)?)?;
        match held {
            Some(labels) if labels.leaders != on => self.labels_command(target, call, Some(ChartLabels { leaders: on, ..labels })),
            _ => Ok(AutoValue::Empty),
        }
    }

    /// `Series.ApplyDataLabels(Type)`: xlDataLabelsShowNone (-4142), ShowValue (2, the default), ShowPercent (3),
    /// ShowLabel (4: the category name), ShowLabelAndPercent (5). Bubble sizes (6) and any other number are 1004.
    pub(super) fn series_apply_labels(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 10 {
            return Err(geometry::bad_count());
        }
        let said = |at: usize| if call.arg(at).is_missing() { Ok(None) } else { geometry::boolean(call.arg(at)).map(Some) };
        let kind = if call.arg(0).is_missing() {
            2
        } else {
            geometry::integer(call.arg(0))?
        };
        let (labels, _, plot_shows, ..) = self.labels_state(target)?;
        let points = labels
            .as_ref()
            .map(|l| l.points.clone())
            .unwrap_or_default();
        let mut next = ChartLabels {
            points,
            ..ChartLabels::default()
        };
        match kind {
            -4142 => {
                return self.labels_command(
                    target,
                    call,
                    Self::no_labels(plot_shows, labels.as_ref()),
                );
            }
            2 => next.value = true,
            3 => next.percent = true,
            4 => next.category = true,
            5 => {
                next.category = true;
                next.percent = true;
            }
            _ => {
                return Err(AutoError::excel(
                    1004,
                    "Unable to get the ApplyDataLabels property of the Series class",
                ));
            }
        }
        // AutoText and HasLeaderLines change nothing that is held here.
        for (at, part) in [
            (1, &mut next.legend_key), (4, &mut next.series), (5, &mut next.category), (6, &mut next.value), (7, &mut next.percent), (8, &mut next.bubble_size),
        ] {
            if let Some(shown) = said(at)? {
                *part = shown;
            }
        }
        if let Some(old) = labels.as_ref() {
            next.position = old.position.clone();
            next.separator = old.separator.clone();
            next.text = old.text.clone();
            next.align.clone_from(&old.align);
            (next.right_to_left, next.turn) = (old.right_to_left, old.turn);
        }
        if let Some(separator) = call.arg(9).as_text() {
            next.separator = Some(separator);
        }
        self.labels_command(target, call, Some(next))
    }

    pub(super) fn series_data_labels(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 1 {
            return Err(geometry::bad_count());
        }
        let (labels, ..) = self.labels_state(target)?;
        if !labels.as_ref().is_some_and(shows) {
            return Err(AutoError::excel(
                1004,
                "Unable to get the DataLabels property of the Series class",
            ));
        }
        let (place, _) = self.series_at(target)?;
        let part = Self::chart_token(target)?;
        let (workbook, sheet, _) = Self::report_key(target)?;
        if call.arg(0).is_missing() {
            return Ok(report(
                workbook,
                sheet,
                "DataLabels",
                ReportItem::DataLabels(part, Self::held_series(target)?),
            ));
        }
        let count = self.point_count(target, place)?;
        let point = Self::point_index(call.arg(0), count)?;
        Ok(report(
            workbook,
            sheet,
            "DataLabel",
            ReportItem::DataLabel(part, Self::held_series(target)?, point),
        ))
    }

    /// The zero-based point a 1-based index names among `count` points; out of range is 1004.
    pub(super) fn point_index(index: &AutoValue, count: usize) -> Result<u32, AutoError> {
        let at = geometry::integer(index)?;
        if at < 1 || at > count as i64 {
            return Err(AutoError::excel(
                1004,
                "Application-defined or object-defined error",
            ));
        }
        Ok((at - 1) as u32)
    }

    /// The number of points of the series at `place`: the values the chart draws for it now.
    pub(super) fn point_count(&self, target: &ObjectRef, place: usize) -> Result<usize, AutoError> {
        let part = Self::chart_token(target)?;
        self.read_host(target, |s, sheet, _| {
            let view = s.host().chart_view_by_part(sheet, &part, true)
                .ok_or_else(|| AutoError::excel(424, "Object required"))?;
            view.plots
                .iter()
                .flat_map(|p| p.series.iter())
                .nth(place)
                // Six names and three values are three points (Excel 16.0.20729).
                .map(|s| if s.values.is_empty() { s.categories.len() } else { s.values.len() })
                .ok_or_else(|| AutoError::excel(424, "Object required"))
        })
    }

    /// `DataLabel.Text`, with the point's value in the label's own number format, else as its cell shows it.
    pub(super) fn label_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        if matches!(&target.key, ObjectKey::Report { item: calc_object_model::ReportItem::Trendline(..), .. }) {
            return self.trendline_text(target);
        }
        let labels = no_args_result(self.labels_shown(target)?)?;
        let point = Self::label_point(target).ok_or_else(geometry::type_mismatch)? as usize;
        // The slice for the second plot of a pie, which the values say nothing of.
        let told = self.series_plot(target).and_then(|(plot, _)| self.second_points(target, plot)).unwrap_or_default();
        let (part, (place, _)) = (Self::chart_token(target)?, self.series_at(target)?);
        let text = self.read_host(target, |s, sheet, _| {
            let view = s.host().chart_view_by_part(sheet, &part, true).ok_or_else(|| AutoError::excel(424, "Object required"))?;
            // A number in the format of the label, where it has one of its own.
            let own_format = |number: f64| {
                let (code, _) = labels.number_format.as_ref().filter(|(_, linked)| !linked)?;
                calc_func::cell_text(&view.format_profile, view.date_system, &calc_value::CalcValue::number(number), code).ok()
            };
            let plots = view.plots.iter().cloned().flat_map(|plot| {
                let round = matches!(plot.kind, crate::chart::ChartKind::Pie | crate::chart::ChartKind::Doughnut);
                plot.series.into_iter().map(move |series| (round, series))
            });
            Ok({plots}.nth(place).and_then(|(round, mut series)| {
                if point == series.values.len() && !told.is_empty() {
                    let other = told.iter().filter_map(|at| series.values.get(*at).copied().flatten()).sum::<f64>();
                    series.values.iter_mut().enumerate().filter(|(at, _)| told.contains(at)).for_each(|(_, value)| *value = None);
                    series.values.push(Some(other));
                    series.label_values.resize(point, None);
                    series.label_values.push(Some(other.to_string()));
                    series.categories.resize(point, None);
                    series.categories.push(Some(calc_value::CalcValue::text(calc_value::ExcelText::from_interop_assignment("Other"))));
                }
                // A text of its own, or that of the cell it shows.
                let field = |name: &str| Some(match name {
                    "CELLRANGE" if series.label_cells.is_empty() => return None,
                    "CELLRANGE" => series.label_cells.get(point).cloned().flatten().unwrap_or_default(),
                    "SERIESNAME" => series.name.clone(),
                    "CATEGORYNAME" | "XVALUE" => match series.categories.get(point).and_then(Option::as_ref) {
                        Some(value) => match value.core_ref() {
                            calc_doc_model::value::CoreRef::Text(text) => text.to_string_lossy(),
                            calc_doc_model::value::CoreRef::Number(number) => number.to_string(),
                            _ => return None,
                        },
                        None => (point + 1).to_string(),
                    },
                    "VALUE" | "YVALUE" => match series.values.get(point).copied().flatten().and_then(own_format) {
                        Some(text) => text,
                        None => series.label_values.get(point)?.clone()?,
                    },
                    "BUBBLESIZE" => series.sizes.get(point).copied().flatten()?.to_string(),
                    _ if !round => return None,
                    _ => {
                        let total: f64 = series.values.iter().flatten().filter(|value| **value > 0.).sum();
                        let share = series.values.get(point).copied().flatten()? / total;
                        // The format is that of the value where the label says both.
                        Some(share).filter(|_| !labels.value).and_then(own_format).unwrap_or_else(|| format!("{}%", (share * 100.).round()))
                    }
                });
                if labels.source.is_some() {
                    let own = &series.labels.as_ref()?.points.iter().find(|(at, _)| *at as usize == point)?.1;
                    let mut text = own.source.as_ref()?.cache.first().cloned().flatten()?;
                    for name in calc_doc_model::LABEL_FIELDS.iter().filter(|_| own.fields) {
                        let held = format!("[{name}]");
                        // What the chart has nothing for keeps its name (Excel 16.0.20729).
                        if text.contains(&held) && let Some(said) = field(name) {
                            text = text.replace(&held, &said);
                        }
                    }
                    return Some(text);
                }
                // A cell beyond the range or a size that is not there leaves no room; an empty cell does.
                let there = |name: &&str| match *name {
                    "CELLRANGE" => series.label_cells.get(point).is_some(),
                    "BUBBLESIZE" => series.sizes.get(point).copied().flatten().is_some(),
                    _ => true,
                };
                let parts = Self::label_field_names(&labels).into_iter().filter(there).map(field).collect::<Option<Vec<_>>>()?;
                Some(parts.join(labels.between()))
            }))
        })?;
        text.map(|text| AutoValue::text(&text)).ok_or_else(|| AutoError::not_modelled("DataLabel.Text of this label", "dc-oxh8w.58"))
    }

    /// `DataLabel.Text = text`: the point's label has a text of its own from then on.
    pub(super) fn label_put_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let text = super::report::text_arg(one_value(call)?)?.replace("\r\n", "\n").replace('\r', "\n");
        if matches!(&target.key, ObjectKey::Report { item: calc_object_model::ReportItem::Trendline(..), .. }) {
            return Err(AutoError::not_modelled("DataLabel.Text of a trendline", "dc-3zb90"));
        }
        self.labels_edit(target, call, |labels| {
            labels.source = Some(calc_doc_model::ChartData { cache: vec![Some(text.clone())], ..Default::default() });
            labels.fields = false;
        })
    }

    /// The fields that labels show one after the other, in the order Excel has them.
    fn label_field_names(labels: &ChartLabels) -> Vec<&'static str> {
        [
            (labels.cells, "CELLRANGE"), (labels.series, "SERIESNAME"), (labels.category, "CATEGORYNAME"), (labels.value, "VALUE"),
            (labels.bubble_size, "BUBBLESIZE"), (labels.percent, "PERCENTAGE"),
        ].into_iter().filter(|(on, _)| *on).map(|(_, name)| name).collect()
    }

    /// `TextRange2.InsertChartField` of labels: the cells whose texts they show, or a field in the text of one label.
    pub(super) fn label_field(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.is_empty() || call.args.len() > 3 {
            return Err(geometry::bad_count());
        }
        let (series, whole) = match Self::element_of(target) {
            Some(calc_object_model::ChartElement::Labels(series)) => (series, None),
            Some(calc_object_model::ChartElement::Label(series, point)) => (series, Some(point)),
            _ => return Err(AutoError::not_modelled(call.label(), "dc-3zb90")),
        };
        let name = match geometry::integer(call.arg(0))? {
            1 => "BUBBLESIZE",
            2 => "CATEGORYNAME",
            3 => "PERCENTAGE",
            4 => "SERIESNAME",
            5 => "VALUE",
            7 => "CELLRANGE",
            6 => return Err(AutoError::not_modelled(format!("{} with a formula", call.label()), "dc-3zb90")),
            _ => return Err(geometry::type_mismatch()),
        };
        let formula = if call.arg(1).is_missing() { String::new() } else { super::report::text_arg(call.arg(1))? };
        let (class, item) = Self::element_owner(&Self::chart_token(target)?, Self::element_of(target).ok_or_else(geometry::type_mismatch)?, "TextRange2");
        let (workbook, sheet, _) = Self::report_key(target)?;
        let label = object(class, ObjectKey::Report { workbook, sheet, item });
        if whole.is_none() {
            // All labels are told their cells only, and `ShowRange` shows them. A text that names no cells is taken, and
            // leaves the labels without any; the other fields change nothing (Excel 16.0.20729).
            if name == "CELLRANGE" && !formula.is_empty() {
                let cells = self.cells_formula(&AutoValue::text(&formula)).ok()
                    .map(|formula| calc_doc_model::ChartData { formula: Some(formula), ..Default::default() });
                self.change_chart(target, call, |chart| {
                    super::chart_groups::series_mut(chart, series)?.label_cells = cells.clone();
                    Ok(())
                })?;
            }
            return Ok(AutoValue::Object(target.clone()));
        }
        let place = if call.arg(2).is_missing() { -1 } else { geometry::integer(call.arg(2))? };
        self.labels_edit(&label, call, |labels| {
            let own = labels.source.as_ref().filter(|source| source.formula.is_none()).and_then(|source| source.cache.first().cloned().flatten());
            // The first field takes the place of what the label showed by itself.
            let mut text = own.unwrap_or_default();
            // A field counts as one letter, and is never cut.
            let mut at = 0;
            let mut left = usize::try_from(place).unwrap_or(usize::MAX);
            while left > 0 && let Some(next) = text[at..].chars().next() {
                let field = calc_doc_model::LABEL_FIELDS.iter().map(|name| name.len() + 2)
                    .find(|length| text[at..].get(1..length - 1).is_some_and(|name| calc_doc_model::LABEL_FIELDS.contains(&name)) && text[at..].get(..*length).is_some_and(|field| field.starts_with('[') && field.ends_with(']')));
                at += field.filter(|_| labels.fields).unwrap_or(next.len_utf8());
                left -= 1;
            }
            text.insert_str(at, &format!("[{name}]"));
            labels.source = Some(calc_doc_model::ChartData { cache: vec![Some(text)], ..Default::default() });
            labels.fields = true;
        })?;
        Ok(AutoValue::Object(target.clone()))
    }

    /// `DataLabel.AutoText`: whether the label says what its parts are, and not a text of its own.
    pub(super) fn label_auto_text(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.member.invoke == InvokeKind::Get {
            no_args(call)?;
            return self.labels_read(target, |labels| AutoValue::Bool(labels.source.is_none()));
        }
        if geometry::boolean(one_value(call)?)? {
            return self.labels_edit(target, call, |labels| labels.source = None);
        }
        let text = self.invoke_named(target, "Text", InvokeKind::Get, &[])?;
        self.invoke_named(target, "Text", InvokeKind::Put, &[text])
    }

    /// `DataLabels.Count`: the labels of a series are one per point.
    pub(super) fn labels_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        Ok(AutoValue::I4(self.points_there(target)? as i32))
    }

    /// `DataLabels.Item(Index)`: the label of one point.
    pub(super) fn labels_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() != 1 {
            return Err(geometry::bad_count());
        }
        self.series_data_labels(target, call)
    }

    /// The point a `DataLabel` object denotes.
    fn label_point(target: &ObjectRef) -> Option<u32> {
        match &target.key {
            ObjectKey::Report {
                item: ReportItem::DataLabel(_, _, point),
                ..
            } => Some(*point),
            _ => None,
        }
    }

    /// What the object shows: the series' labels, or for a point's label its own state (else the series').
    pub(super) fn labels_shown(&self, target: &ObjectRef) -> Result<Option<ChartLabels>, AutoError> {
        let (labels, ..) = self.labels_state(target)?;
        let Some(point) = Self::label_point(target) else {
            return Ok(labels.filter(shows));
        };
        let Some(labels) = labels else {
            return Ok(None);
        };
        let own = labels
            .points
            .iter()
            .find(|(i, _)| *i == point)
            .map(|(_, own)| ChartLabels {
                number_format: own.number_format.clone().or_else(|| labels.number_format.clone()),
                turn: own.turn.or(labels.turn),
                ..own.clone()
            });
        Ok(Some(own.unwrap_or_else(|| ChartLabels {
            points: Vec::new(),
            ..labels
        }))
        .filter(shows))
    }

    pub(super) fn labels_read<T>(
        &self,
        target: &ObjectRef,
        read: impl Fn(&ChartLabels) -> T,
    ) -> Result<T, AutoError> {
        no_args_result(self.labels_shown(target)?.as_ref().map(read))
    }

    /// Change one part of the labels the object shows now; the labels must still show something.
    pub(super) fn labels_edit(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        edit: impl Fn(&mut ChartLabels),
    ) -> Reply {
        let Some(point) = Self::label_point(target) else {
            let (labels, ..) = self.labels_state(target)?;
            // Labels that show nothing are gone, but an object got before still takes a setting that brings them back.
            let mut next = labels.filter(shows).unwrap_or_default();
            edit(&mut next);
            // The legend's key alone keeps no label (Excel 16.0.20729).
            if !shows(&ChartLabels { legend_key: false, ..next.clone() }) {
                // Excel's data labels with nothing to show are gone.
                return self.series_put_has_labels_off(target, call);
            }
            return self.labels_command(target, call, Some(next));
        };
        let (labels, ..) = self.labels_state(target)?;
        let mut series = labels.filter(|labels| shows(labels) || !labels.points.is_empty()).ok_or_else(|| {
            AutoError::excel(1004, "Unable to set the property of the DataLabel class")
        })?;
        let mut next = self.labels_shown(target)?.ok_or_else(|| {
            AutoError::excel(1004, "Unable to set the property of the DataLabel class")
        })?;
        // Carry only this point's format override into the saved point, so an inherited format can still change.
        next.number_format = series.points.iter().find(|(i, _)| *i == point)
            .and_then(|(_, own)| own.number_format.clone());
        edit(&mut next);
        // A point's label that shows nothing is deleted (`c:delete`); it keeps the point's place among the overrides.
        next.deleted = !shows(&ChartLabels {
            deleted: false,
            ..next.clone()
        });
        next.points = Vec::new();
        series.points.retain(|(i, _)| *i != point);
        series.points.push((point, next));
        series.points.sort_by_key(|(i, _)| *i);
        self.labels_command(target, call, Some(series))
    }
    fn series_put_has_labels_off(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let (labels, _, plot_shows, ..) = self.labels_state(target)?;
        self.labels_command(target, call, Self::no_labels(plot_shows, labels.as_ref()))
    }

    /// `DataLabel.Delete`: the point's label goes (`DataLabels.Delete` takes the series' labels).
    pub(super) fn labels_delete(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        if Self::label_point(target).is_none() {
            return self.series_put_has_labels_off(target, call);
        }
        self.labels_edit(target, call, |l| {
            l.value = false;
            l.category = false;
            l.series = false;
            l.percent = false;
            (l.cells, l.legend_key, l.bubble_size) = (false, false, false);
        })
    }

    pub(super) fn flag_get(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        get: fn(&ChartLabels) -> bool,
    ) -> Reply {
        no_args(call)?;
        Ok(AutoValue::Bool(self.labels_read(target, get)?))
    }
    pub(super) fn flag_put(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        set: fn(&mut ChartLabels, bool),
    ) -> Reply {
        let on = geometry::boolean(one_value(call)?)?;
        self.labels_edit(target, call, |l| set(l, on))
    }
    pub(super) fn labels_show_value(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.flag_get(t, c, |l| l.value)
    }
    pub(super) fn labels_put_show_value(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.flag_put(t, c, |l, on| l.value = on)
    }
    pub(super) fn labels_show_category(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.flag_get(t, c, |l| l.category)
    }
    pub(super) fn labels_put_show_category(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.flag_put(t, c, |l, on| l.category = on)
    }
    pub(super) fn labels_show_series(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.flag_get(t, c, |l| l.series)
    }
    pub(super) fn labels_put_show_series(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.flag_put(t, c, |l, on| l.series = on)
    }
    pub(super) fn labels_show_percent(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.flag_get(t, c, |l| l.percent)
    }
    pub(super) fn labels_put_show_percent(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        self.flag_put(t, c, |l, on| l.percent = on)
    }

    /// The positions the series' plot allows for its labels, the first being what Excel reports when the file states
    /// none (`c:dLblPos` absent): clustered columns and bars label outside the end, stacked ones in the centre, line,
    /// scatter and radar labels sit right of the point, a pie's are best fit. Areas and doughnuts have no position.
    fn position_choices(&self, target: &ObjectRef) -> Result<&'static [i32], AutoError> {
        let (_, _, _, plot, _) = self.labels_state(target)?;
        let (kind, grouping) = self.real_chart(target, |c| {
            c.plots
                .get(plot as usize)
                .map(|p| (p.kind.clone(), p.grouping.clone()))
                .unwrap_or_default()
        })?;
        Ok(match (kind.as_str(), grouping.as_deref()) {
            ("barChart" | "bar3DChart", Some("stacked" | "percentStacked")) => &[-4108, 3, 4],
            ("barChart" | "bar3DChart", _) => &[2, -4108, 3, 4],
            ("radarChart", _) => &[2],
            ("lineChart" | "line3DChart" | "scatterChart", _) => {
                &[-4152, -4108, -4131, 0, 1]
            }
            ("pieChart" | "pie3DChart", _) => &[5, -4108, 3, 2],
            _ => &[],
        })
    }

    /// `DataLabels.Position`: the `XlDataLabelPosition` of the labels; unstated it is the first choice of the chart
    /// type (see [`Self::position_choices`]; Excel's answers are asked in RUN-ON-WINDOWS, dc-oxh8w.29).
    pub(super) fn labels_position(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let position = self.labels_read(target, |l| l.position.clone())?;
        match position {
            Some(p) => POSITIONS
                .iter()
                .find(|(_, name)| *name == p)
                .map(|(code, _)| AutoValue::I4(*code))
                .ok_or_else(|| AutoError::not_modelled(format!("DataLabels.Position {p}"), POINTS)),
            // The labels of a doughnut and of areas are in the middle, and stay there.
            None if self.real_chart(target, |chart| chart.plots.iter().all(|plot| matches!(plot.kind.as_str(), "doughnutChart" | "areaChart")))? => Ok(AutoValue::I4(-4108)),
            // The labels of a pie with a second plot stand where they fit best.
            None if self.real_chart(target, |chart| chart.plots.iter().all(|plot| plot.kind == "ofPieChart"))? => Ok(AutoValue::I4(5)),
            None => match self.position_choices(target)?.first() {
                Some(code) => Ok(AutoValue::I4(*code)),
                None => Err(AutoError::excel(
                    1004,
                    "Unable to get the Position property of the DataLabels class",
                )),
            },
        }
    }
    pub(super) fn labels_put_position(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let code = geometry::integer(one_value(call)?)?;
        let name = POSITIONS
            .iter()
            .find(|(c, _)| i64::from(*c) == code)
            .map(|(_, n)| (*n).to_owned())
            .filter(|_| {
                self.position_choices(target)
                    .is_ok_and(|choices| choices.iter().any(|c| i64::from(*c) == code))
            })
            .ok_or_else(|| {
                AutoError::excel(
                    1004,
                    "Unable to set the Position property of the DataLabels class",
                )
            })?;
        self.labels_edit(target, call, |l| l.position = Some(name.clone()))
    }
    /// `DataLabels.NumberFormat`: the code the labels state; "General" when they state none (they follow the source).
    pub(super) fn labels_number_format(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        if let Some(format) = self.trendline_format(target)? {
            return Ok(AutoValue::text(&format));
        }
        let format = self.labels_read(target, |l| l.number_format.clone())?;
        Ok(AutoValue::text(
            format.as_ref().map_or("General", |(code, _)| code.as_str()),
        ))
    }
    /// `DataLabels.NumberFormat = code` states the code and unlinks it from the source.
    pub(super) fn labels_put_number_format(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let code = super::report::text_arg(one_value(call)?)?;
        if code.is_empty() || code.chars().count() > 255 {
            return Err(AutoError::excel(
                1004,
                "Unable to set the NumberFormat property of the DataLabels class",
            ));
        }
        if self.trendline_format(target)?.is_some() {
            return self.put_trendline_format(target, call, &code);
        }
        self.labels_edit(target, call, |l| {
            l.number_format = Some((code.clone(), false))
        })
    }
    /// `DataLabels.NumberFormatLinked`: whether the labels show the source cells' format (no `c:numFmt`, or one linked).
    pub(super) fn labels_number_format_linked(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.flag_get(target, call, |l| {
            l.number_format.as_ref().is_none_or(|(_, linked)| *linked)
        })
    }
    /// `NumberFormatLinked = True` follows the source again; `False` keeps the code shown now (General when none).
    pub(super) fn labels_put_number_format_linked(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
    ) -> Reply {
        let on = geometry::boolean(one_value(call)?)?;
        let format = if on {
            if Self::label_point(target).is_some()
                && self.labels_state(target)?.0.and_then(|l| l.number_format)
                    .is_some_and(|(_, linked)| !linked)
            {
                return Err(AutoError::not_modelled(
                    "DataLabel.NumberFormatLinked overriding an unlinked series format",
                    POINTS,
                ));
            }
            None
        } else {
            let code = self.labels_read(target, |l| {
                l.number_format.as_ref().map_or("General", |(code, _)| code).to_owned()
            })?;
            Some((code, false))
        };
        self.labels_edit(target, call, |l| l.number_format.clone_from(&format))
    }
    pub(super) fn labels_separator(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let separator = self.labels_read(target, |l| l.separator.clone())?;
        // Without one of their own: xlDataLabelSeparatorDefault.
        Ok(separator.as_deref().map_or(AutoValue::I4(1), AutoValue::text))
    }
    pub(super) fn labels_put_separator(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let text = super::report::text_arg(one_value(call)?)?;
        self.labels_edit(target, call, |l| l.separator = Some(text.clone()))
    }
}

fn one_value<'a>(call: &'a Call<'_>) -> Result<&'a AutoValue, AutoError> {
    match &call.args[..] {
        [v] => Ok(v),
        _ => Err(geometry::bad_count()),
    }
}

fn no_args_result<T>(value: Option<T>) -> Result<T, AutoError> {
    value
        .ok_or_else(|| AutoError::excel(1004, "Unable to get the property of the DataLabels class"))
}
