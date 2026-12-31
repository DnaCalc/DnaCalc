//! The parts of a chart that a macro switches on and off: `Chart.Legend`, `Chart.SetElement`, the gridlines of an axis,
//! and the deletion of a whole chart (dc-zjsg.6). The changes are those of the Chart Design tab ([`ChartDesign`]).

use super::report::report;
use super::*;
use crate::ChartDesign;
use InvokeKind::{Get, Method, Put};
use calc_object_model::ReportItem;

const OWNER: &str = "dc-zjsg.6";

/// `XlLegendPosition` with the place the file writes.
const LEGEND_PLACES: [(i32, &str); 5] = [(-4107, "b"), (2, "tr"), (-4131, "l"), (-4152, "r"), (-4160, "t")];

pub(super) fn one<'a>(call: &'a Call<'_>) -> Result<&'a AutoValue, AutoError> {
    match call.args.as_slice() {
        [value] => Ok(value),
        _ => Err(geometry::bad_count()),
    }
}

/// `MsoChartElementType` as changes of the Chart Design tab. `None` for the elements not modelled.
fn element(value: i64) -> Option<Vec<ChartDesign>> {
    let legend = |place: &str| vec![ChartDesign::Legend(Some(place.into()))];
    let title = |vertical, text: &str| vec![ChartDesign::AxisTitle { vertical, title: Some(text.into()) }];
    let grid = |vertical, major, minor| vec![
        ChartDesign::Gridlines { vertical, minor: false, shown: major },
        ChartDesign::Gridlines { vertical, minor: true, shown: minor },
    ];
    let labels = |place: &str| vec![ChartDesign::Labels(Some(Some(place.into())))];
    Some(match value {
        0 => vec![ChartDesign::Title(None)],
        100 => vec![ChartDesign::Legend(None)],
        101 => legend("r"),
        102 => legend("t"),
        103 => legend("l"),
        104 => legend("b"),
        200 => vec![ChartDesign::Labels(None)],
        201 => vec![ChartDesign::Labels(Some(None))],
        202 => labels("ctr"),
        203 => labels("inEnd"),
        204 => labels("inBase"),
        205 => labels("outEnd"),
        206 => labels("l"),
        207 => labels("r"),
        208 => labels("t"),
        209 => labels("b"),
        210 => labels("bestFit"),
        300 => vec![ChartDesign::AxisTitle { vertical: false, title: None }],
        301 | 305 => title(false, "Axis Title"),
        306 => vec![ChartDesign::AxisTitle { vertical: true, title: None }],
        // Rotated is how the title of an upright axis stands by itself.
        307 | 309 => title(true, "Axis Title"),
        500 => vec![ChartDesign::DataTable(None)],
        501 => vec![ChartDesign::DataTable(Some(false))],
        502 => vec![ChartDesign::DataTable(Some(true))],
        328 => grid(true, false, false),
        329 => grid(true, false, true),
        330 => grid(true, true, false),
        331 => grid(true, true, true),
        332 => grid(false, false, false),
        333 => grid(false, false, true),
        334 => grid(false, true, false),
        335 => grid(false, true, true),
        348 => vec![ChartDesign::Axis { vertical: false, shown: false }],
        349 => vec![ChartDesign::Axis { vertical: false, shown: true }],
        352 => vec![ChartDesign::Axis { vertical: true, shown: false }],
        353 => vec![ChartDesign::Axis { vertical: true, shown: true }],
        _ => return None,
    })
}

/// `XlChartType` that `ChartWizard` gives for its `Gallery` and `Format` (Excel 16.0.20729).
fn wizard_type(gallery: i64, format: i64) -> Option<i32> {
    Some(match (gallery, format) {
        (1, 1) => 76,
        (2, 1) => 57,
        (2, 3) => 58,
        (3, 1 | 2) => 51,
        (4, 1 | 4) => 65,
        (5, 1) => 5,
        (6, 1) | (-4151, 1) => 81,
        (-4101, 1) => -4101,
        (-4100, 1) => 54,
        (-4169, 1 | 3) => -4169,
        (-4120, 1) => 80,
        (-4098, 1) => 78,
        (-4102, 1) => -4102,
        _ => return None,
    })
}

impl WorkbookAutomation {
    /// `ChartWizard Source, Gallery, Format, PlotBy, CategoryLabels, SeriesLabels, HasLegend, Title, CategoryTitle,
    /// ValueTitle, ExtraTitle`: each that is given changes that part of the chart.
    fn chart_wizard(&self, t: &ObjectRef, c: &Call<'_>) -> Reply {
        let given = |at: usize| Some(c.arg(at)).filter(|value| !matches!(value, AutoValue::Missing));
        let kind = match (given(1), given(2)) {
            (Some(gallery), format) => {
                let format = format.map_or(Ok(1), geometry::integer)?;
                let kind = wizard_type(geometry::integer(gallery)?, format);
                Some(kind.ok_or_else(|| AutoError::not_modelled("Chart.ChartWizard with this Gallery and Format", "dc-3zb90"))?)
            }
            (None, None) => None,
            (None, Some(_)) => return Err(AutoError::not_modelled("Chart.ChartWizard with a Format alone", "dc-3zb90")),
        };
        for at in [4, 5] {
            if given(at).map(geometry::integer).transpose()?.is_some_and(|labels| labels != 1) {
                return Err(AutoError::not_modelled("Chart.ChartWizard with other than one row or column of labels", "dc-3zb90"));
            }
        }
        if given(10).is_some() {
            return Err(AutoError::not_modelled("Chart.ChartWizard with ExtraTitle", "dc-3zb90"));
        }
        match (given(0), given(3)) {
            (Some(source), by) => {
                let args: Vec<_> = [Some(source), by].into_iter().flatten().cloned().collect();
                self.invoke_named(t, "SetSourceData", Method, &args)?;
            }
            (None, Some(by)) => drop(self.invoke_named(t, "PlotBy", Put, std::slice::from_ref(by))?),
            (None, None) => {}
        }
        if let Some(kind) = kind {
            self.invoke_named(t, "ChartType", Put, &[AutoValue::I4(kind)])?;
        }
        if let Some(legend) = given(6) {
            self.invoke_named(t, "HasLegend", Put, std::slice::from_ref(legend))?;
        }
        let entitle = |owner: &ObjectRef, title: &str, text: &AutoValue| {
            self.invoke_named(owner, "HasTitle", Put, &[AutoValue::Bool(true)])?;
            let AutoValue::Object(title) = self.invoke_named(owner, title, Get, &[])? else { return Err(geometry::type_mismatch()) };
            self.invoke_named(&title, "Text", Put, std::slice::from_ref(text))
        };
        if let Some(text) = given(7) {
            entitle(t, "ChartTitle", text)?;
        }
        for (at, axis) in [(8, 1), (9, 2)] {
            if let Some(text) = given(at) {
                let AutoValue::Object(axis) = self.invoke_named(t, "Axes", Method, &[AutoValue::I4(axis)])? else { return Err(geometry::type_mismatch()) };
                entitle(&axis, "AxisTitle", text)?;
            }
        }
        Ok(AutoValue::Empty)
    }

    pub(super) fn register_chart_parts(handlers: &mut Handlers<Self>) {
        let mut on = |interface: &str, member: &str, kind, handler: calc_object_model::Handler<Self>| {
            handlers.on(interface, member, kind, handler);
        };
        on("ChartObject", "Delete", Method, |m, t, c| {
            no_args(c)?;
            let name = m.chart_name_of(t)?;
            // The active chart hears that it is left while it is still there (Excel 16.0.20729).
            let (part, (_, sheet, _)) = (Self::chart_token(t)?, Self::report_key(t)?);
            m.with_write(|session| {
                if session.selected_chart().is_some_and(|(on, active)| on == sheet && active == part) {
                    m.runtime().select_no_object(session);
                }
                Ok(AutoValue::Empty)
            })?;
            m.delete_drawing(t, c, &AutoValue::text(&name))?;
            Ok(AutoValue::Bool(true))
        });
        on("Chart", "Legend", Get, |m, t, c| {
            no_args(c)?;
            if m.real_chart(t, |chart| chart.legend.is_none())? {
                return Err(AutoError::excel(1004, "Method 'Legend' of object '_Chart' failed"));
            }
            let part = Self::chart_token(t)?;
            let (workbook, sheet, _) = Self::report_key(t)?;
            Ok(report(workbook, sheet, "Legend", ReportItem::Chart(part)))
        });
        on("Legend", "Position", Get, |m, t, c| {
            no_args(c)?;
            let place = m.real_chart(t, |chart| chart.legend.clone())?;
            let place = place.as_deref().filter(|place| !place.is_empty()).unwrap_or("r");
            let found = LEGEND_PLACES.iter().find(|(_, known)| *known == place);
            found.map(|(value, _)| AutoValue::I4(*value))
                .ok_or_else(|| AutoError::not_modelled(format!("Legend.Position {place}"), OWNER))
        });
        on("Legend", "Position", Put, |m, t, c| {
            let value = geometry::integer(one(c)?)?;
            let (_, place) = LEGEND_PLACES.iter().find(|(known, _)| i64::from(*known) == value)
                .ok_or_else(|| AutoError::excel(1004, "Unable to set the Position property of the Legend class"))?;
            m.design_chart(t, c, &[ChartDesign::Legend(Some((*place).into()))])
        });
        for member in ["Delete", "Clear"] {
            on("Legend", member, Method, |m, t, c| {
                no_args(c)?;
                m.design_chart(t, c, &[ChartDesign::Legend(None)])?;
                Ok(AutoValue::Bool(true))
            });
        }
        on("Chart", "ChartWizard", Method, Self::chart_wizard);
        on("Chart", "SetElement", Method, |m, t, c| {
            let value = geometry::integer(one(c)?)?;
            // A title or a legend over the plot, or beside it: the one it has stays.
            let part = |name: &str| match m.invoke_named(t, name, Get, &[])? {
                AutoValue::Object(part) => Ok(part),
                _ => Err(geometry::type_mismatch()),
            };
            if matches!(value, 1 | 2) {
                m.invoke_named(t, "HasTitle", Put, &[AutoValue::Bool(true)])?;
                return m.invoke_named(&part("ChartTitle")?, "IncludeInLayout", Put, &[AutoValue::Bool(value == 2)]);
            }
            if matches!(value, 101..=106) {
                let place = match value { 105 => 101, 106 => 103, place => place };
                m.design_chart(t, c, &element(place).unwrap_or_default())?;
                return m.invoke_named(&part("Legend")?, "IncludeInLayout", Put, &[AutoValue::Bool(value < 105)]);
            }
            // The title of the upright axis, written level.
            if value == 311 {
                m.design_chart(t, c, &element(307).unwrap_or_default())?;
                let AutoValue::Object(axis) = m.invoke_named(t, "Axes", Method, &[AutoValue::I4(2)])? else { return Err(geometry::type_mismatch()) };
                let AutoValue::Object(title) = m.invoke_named(&axis, "AxisTitle", Get, &[])? else { return Err(geometry::type_mismatch()) };
                return m.invoke_named(&title, "Orientation", Put, &[AutoValue::I4(-4128)]);
            }
            let changes = element(value)
                .ok_or_else(|| AutoError::not_modelled(format!("Chart.SetElement {value}"), OWNER))?;
            m.design_chart(t, c, &changes)
        });
        for (member, minor) in [("HasMajorGridlines", false), ("HasMinorGridlines", true)] {
            on("Axis", member, Get, if minor {
                |m, t, c| { no_args(c)?; Ok(AutoValue::Bool(m.axis_read(t, "HasMinorGridlines", |axis| axis.minor_gridlines.is_some())?)) }
            } else {
                |m, t, c| { no_args(c)?; Ok(AutoValue::Bool(m.axis_read(t, "HasMajorGridlines", |axis| axis.major_gridlines.is_some())?)) }
            });
            on("Axis", member, Put, |m, t, c| {
                let shown = geometry::boolean(one(c)?)?;
                if Self::axis_key(t)? > super::chart_axes::SECONDARY {
                    return m.change_axis(t, c, |axis| {
                        let lines = if c.member.name == "HasMinorGridlines" { &mut axis.minor_gridlines } else { &mut axis.major_gridlines };
                        if lines.is_some() != shown {
                            *lines = shown.then(Default::default);
                        }
                        Ok(())
                    });
                }
                let vertical = m.axis_read(t, &c.member.name, |axis| matches!(axis.position.as_deref(), Some("l" | "r")))?;
                m.design_chart(t, c, &[ChartDesign::Gridlines { vertical, minor: c.member.name == "HasMinorGridlines", shown }])
            });
        }
        on("Axis", "MajorGridlines", Get, |m, t, c| m.axis_gridlines(t, c, false));
        on("Axis", "MinorGridlines", Get, |m, t, c| m.axis_gridlines(t, c, true));
        // `chart_element_member` answers these.
        on("Gridlines", "Delete", Method, |_, _, _| Err(geometry::type_mismatch()));
        on("Axis", "Delete", Method, |m, t, c| {
            no_args(c)?;
            let kind = Self::axis_key(t)?;
            if kind > super::chart_axes::SECONDARY {
                let (part, (workbook, sheet, _)) = (Self::chart_token(t)?, Self::report_key(t)?);
                let chart = object("Chart", ObjectKey::Report { workbook, sheet, item: ReportItem::Chart(part) });
                let of = [AutoValue::I4(i32::from(kind % super::chart_axes::SECONDARY)), AutoValue::I4(2), AutoValue::Bool(false)];
                m.invoke_named(&chart, "HasAxis", Put, &of)?;
                return Ok(AutoValue::Bool(true));
            }
            let vertical = m.axis_read(t, "Delete", |axis| matches!(axis.position.as_deref(), Some("l" | "r")))?;
            m.design_chart(t, c, &[ChartDesign::Axis { vertical, shown: false }])?;
            Ok(AutoValue::Bool(true))
        });
    }

    fn chart_name_of(&self, target: &ObjectRef) -> Result<String, AutoError> {
        self.real_chart(target, |chart| chart.name.clone())
    }

    /// What was just added to the chart takes the look of the chart's style.
    pub(super) fn dress(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if self.real_chart(target, |chart| chart.looks.style > 48)? { self.change_chart(target, call, |_| Ok(())) } else { Ok(AutoValue::Empty) }
    }

    /// Changes the chart the object denotes, or belongs to, in one step; a chart left as it was is no edit. A step before
    /// this one, of the same member, may have made the chart anew.
    pub(super) fn change_chart(
        &self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&mut calc_doc_model::Chart) -> Result<(), AutoError>,
    ) -> Reply {
        let renewed = self.of_renewed_chart(target);
        let target = renewed.as_ref().unwrap_or(target);
        let (part, (_, sheet, _)) = (Self::chart_token(target)?, Self::report_key(target)?);
        self.drawing_edits(call, |session| {
            let host = session.host();
            let held = host.model().definitions().charts(sheet).iter().find(|chart| chart.part == part)
                .ok_or_else(|| AutoError::excel(424, "Object required"))?;
            let mut chart = host.current_chart(sheet, held).into_owned();
            change(&mut chart)?;
            crate::chart::forget_removed(&mut chart);
            session.prepare_changed_chart(sheet, chart)
                .map_err(|error| AutoError::not_modelled(format!("{}: {error}", call.label()), super::chart_groups::OWNER))
        })
    }

    /// Changes of the Chart Design tab, each on the chart as the one before left it.
    pub(super) fn design_chart(&self, target: &ObjectRef, call: &Call<'_>, changes: &[ChartDesign]) -> Reply {
        let renewed = self.of_renewed_chart(target);
        let target = renewed.as_ref().unwrap_or(target);
        let (name, (workbook, sheet, _)) = (self.chart_name_of(target)?, Self::report_key(target)?);
        let part = Self::chart_token(target)?;
        for change in changes {
            self.drawing_edits(call, |session| {
                session.prepare_chart_design(sheet, &name, change)
                    .map_err(|error| AutoError::not_modelled(format!("{}: {error}", call.label()), OWNER))
            })?;
        }
        let now = self.read_host(target, |session, sheet, _| {
            let charts = session.host().model().definitions().charts(sheet);
            let gone = !charts.iter().any(|chart| chart.part == part);
            Ok(charts.iter().find(|chart| gone && chart.name == name).map(|chart| chart.part.clone()))
        })?;
        if let Some(now) = now {
            self.runtime().app.renewed_charts.borrow_mut().insert((workbook, part), now);
        }
        Ok(AutoValue::Empty)
    }
}
