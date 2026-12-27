//! What an axis of a chart shows besides its scale (dc-3zb90): the collection `Axes`, tick marks, where the labels stand,
//! how many categories a label and a mark count for, where the axes cross, logarithms, units of time and of numbers, and
//! the names of the categories.
//!
//! `Crosses` and `CrossesAt` of an axis say where the other axis crosses it. The file has that at the other axis.

use super::chart_axes::{axis_mut, axis_of, SECONDARY};
use super::chart_elements::method_failed;
use super::chart_groups::OWNER;
use super::chart_parts::one;
use super::report_draw::number;
use super::*;
use InvokeKind::{Get, Method, Put};
use calc_doc_model::{Chart, ChartAxis};
use calc_object_model::{Handler, ReportItem};

const CUSTOM: i64 = -4114;
const NONE: i64 = -4142;
const AUTOMATIC: i64 = -4105;

const TICKS: [(i64, &str); 4] = [(4, "cross"), (2, "in"), (NONE, "none"), (3, "out")];
const TIMES: [&str; 3] = ["days", "months", "years"];
/// `XlDisplayUnit`, the names in the file, the numbers and what the label says.
const UNITS: [(i64, &str, f64, &str); 9] = [
    (-2, "hundreds", 1e2, "Hundreds"),
    (-3, "thousands", 1e3, "Thousands"),
    (-4, "tenThousands", 1e4, "x 10000"),
    (-5, "hundredThousands", 1e5, "x 100000"),
    (-6, "millions", 1e6, "Millions"),
    (-7, "tenMillions", 1e7, "x 10000000"),
    (-8, "hundredMillions", 1e8, "x 100000000"),
    (-9, "billions", 1e9, "Billions"),
    (-10, "trillions", 1e12, "Trillions"),
];

fn failed(call: &Call<'_>) -> AutoError {
    let way = if call.member.invoke == Get { "get" } else { "set" };
    AutoError::excel(1004, format!("Unable to {way} the {} property of the {} class", call.member.name, call.label().split('.').next().unwrap_or("Axis")))
}

fn category(axis: &ChartAxis) -> bool {
    matches!(axis.kind.as_str(), "catAx" | "dateAx")
}

/// The axis that crosses the one of `kind`.
fn crossing(chart: &Chart, kind: u8) -> Option<&ChartAxis> {
    let axis = axis_of(chart, kind)?;
    let other = axis.cross_axis.or_else(|| axis_of(chart, 3 - kind % SECONDARY + kind / SECONDARY * SECONDARY).map(|axis| axis.id))?;
    chart.axes.iter().find(|one| one.id == other)
}

impl WorkbookAutomation {
    pub(super) fn register_axis_details(handlers: &mut Handlers<Self>) {
        let mut on = |interface: &str, member: &str, kind, handler: Handler<Self>| {
            handlers.on(interface, member, kind, handler);
        };
        on("Axes", "Count", Get, |m, t, c| {
            no_args(c)?;
            let shown = |chart: &Chart| [1, 2, 3, 11, 12].iter().filter(|kind| axis_of(chart, **kind).is_some_and(|axis| !axis.deleted)).count();
            Ok(AutoValue::I4(m.real_chart(t, shown)? as i32))
        });
        for member in ["Item", "_Default"] {
            on("Axes", member, Method, |m, t, c| {
                if c.arg(0).is_missing() {
                    return Err(geometry::bad_count());
                }
                m.chart_axes(t, c)
            });
        }
        on("Axis", "AxisGroup", Get, |m, t, c| {
            no_args(c)?;
            m.axis_read(t, "AxisGroup", |_| ())?;
            Ok(AutoValue::I4(if Self::axis_key(t)? > SECONDARY { 2 } else { 1 }))
        });
        for member in ["MajorTickMark", "MinorTickMark"] {
            on("Axis", member, Get, |m, t, c| {
                no_args(c)?;
                let mark = m.axis_read(t, &c.member.name, |axis| if c.member.name == "MajorTickMark" { axis.major_tick.clone() } else { axis.minor_tick.clone() })?;
                let found = TICKS.iter().find(|(_, name)| Some(*name) == mark.as_deref()).map_or(NONE, |(value, _)| *value);
                Ok(AutoValue::I4(found as i32))
            });
            on("Axis", member, Put, |m, t, c| {
                let value = geometry::integer(one(c)?)?;
                let (_, name) = TICKS.iter().find(|(known, _)| *known == value).ok_or_else(|| failed(c))?;
                m.change_axis(t, c, |axis| {
                    let mark = if c.member.name == "MajorTickMark" { &mut axis.major_tick } else { &mut axis.minor_tick };
                    *mark = Some((*name).to_owned());
                    Ok(())
                })
            });
        }
        on("Axis", "TickLabelPosition", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.axis_read(t, "TickLabelPosition", |axis| match axis.labels_at.as_deref() {
                _ if axis.tick_labels_hidden => NONE as i32,
                Some("high") => -4127,
                Some("low") => -4134,
                _ => 4,
            })?))
        });
        on("Axis", "TickLabelPosition", Put, |m, t, c| {
            let (hidden, at) = match geometry::integer(one(c)?)? {
                NONE => (true, None),
                -4127 => (false, Some("high")),
                -4134 => (false, Some("low")),
                4 => (false, None),
                _ => return Err(failed(c)),
            };
            m.change_axis(t, c, |axis| {
                (axis.tick_labels_hidden, axis.labels_at) = (hidden, at.map(Into::into));
                Ok(())
            })
        });
        on("TickLabels", "Delete", Method, |m, t, c| {
            no_args(c)?;
            m.change_axis(t, c, |axis| {
                (axis.tick_labels_hidden, axis.labels_at) = (true, None);
                Ok(())
            })?;
            Ok(AutoValue::Bool(true))
        });
        for kind in [Get, Put] {
            on("TickLabels", "NumberFormatLocal", kind, |m, t, c| m.invoke_named(t, "NumberFormat", c.member.invoke, &c.args));
        }
        // How far the names stand from the line, how lines of a name are aligned, and whether names stand in levels.
        for member in ["Offset", "Alignment", "MultiLevel"] {
            on("TickLabels", member, Get, |m, t, c| {
                no_args(c)?;
                // The value axis has a distance too, that no file keeps, and answers the others with an error of its own.
                let axis = m.axis_where(t, c, |axis| category(axis) || axis.kind == "valAx")?;
                if axis.kind == "valAx" && c.member.name != "Offset" {
                    return Err(AutoError::excel(440, "Automation error"));
                }
                let held = |name: &str| axis.settings.get(name).map(String::as_str);
                Ok(match c.member.name.as_str() {
                    "Offset" => AutoValue::I4(held("lblOffset").and_then(|offset| offset.trim_end_matches('%').parse().ok()).unwrap_or(100)),
                    "Alignment" => AutoValue::I4(match held("lblAlgn") {
                        Some("l") => -4131,
                        Some("r") => -4152,
                        _ => -4108,
                    }),
                    _ => AutoValue::Bool(!matches!(held("noMultiLvlLbl"), Some("1" | "true"))),
                })
            });
            on("TickLabels", member, Put, |m, t, c| {
                let axis = m.axis_where(t, c, |axis| category(axis) || axis.kind == "valAx")?;
                if axis.kind == "valAx" && c.member.name != "Offset" {
                    return Err(AutoError::excel(-2147467259, "Parameter not valid"));
                }
                let (name, value) = match c.member.name.as_str() {
                    "Offset" => ("lblOffset", u32::try_from(geometry::integer(one(c)?)?).ok().filter(|offset| *offset <= 1000).ok_or_else(|| AutoError::excel(1004, "Parameter not valid"))?.to_string()),
                    "Alignment" => ("lblAlgn", match geometry::integer(one(c)?)? {
                        -4131 => "l",
                        -4152 => "r",
                        -4108 => "ctr",
                        _ => return Err(method_failed(c)),
                    }.to_owned()),
                    _ => ("noMultiLvlLbl", if geometry::boolean(one(c)?)? { "0" } else { "1" }.to_owned()),
                };
                m.change_axis(t, c, |axis| {
                    match (name, value.as_str()) {
                        ("lblAlgn", "ctr") | ("lblOffset", "100") | ("noMultiLvlLbl", "0") => _ = axis.settings.remove(name),
                        _ => _ = axis.settings.insert(name.to_owned(), value.clone()),
                    }
                    Ok(())
                })
            });
        }
        on("TickLabels", "Depth", Get, |m, t, c| {
            no_args(c)?;
            m.axis_read(t, "Depth", |_| AutoValue::I4(1))
        });

        on("Axis", "MinorUnit", Get, |m, t, c| {
            no_args(c)?;
            match m.value_axis(t, c)?.minor_unit.and_then(|unit| unit.trim().parse().ok()) {
                Some(unit) => Ok(AutoValue::R8(unit)),
                None => match m.invoke_named(t, "MajorUnit", Get, &[])? {
                    AutoValue::R8(major) => Ok(AutoValue::R8(major / 5.)),
                    _ => Err(failed(c)),
                },
            }
        });
        on("Axis", "MinorUnit", Put, |m, t, c| {
            m.value_axis(t, c)?;
            let unit = number(one(c)?)?;
            if !unit.is_finite() || unit <= 0. {
                return Err(failed(c));
            }
            // The major unit is never the smaller one.
            let raised = matches!(m.invoke_named(t, "MajorUnit", Get, &[])?, AutoValue::R8(major) if major < unit);
            m.change_axis(t, c, |axis| {
                axis.minor_unit = Some(unit.to_string());
                if raised {
                    axis.major_unit = Some(unit.to_string());
                }
                Ok(())
            })
        });
        on("Axis", "MinorUnitIsAuto", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::Bool(m.value_axis(t, c)?.minor_unit.is_none()))
        });
        on("Axis", "MinorUnitIsAuto", Put, |m, t, c| {
            let held = m.value_axis(t, c)?.minor_unit;
            if geometry::boolean(one(c)?)? {
                return m.change_axis(t, c, |axis| {
                    axis.minor_unit = None;
                    Ok(())
                });
            }
            if held.is_some() { Ok(AutoValue::Empty) } else { m.invoke_named(t, "MinorUnit", Put, &[m.invoke_named(t, "MinorUnit", Get, &[])?]) }
        });
        on("Axis", "ScaleType", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(if m.value_axis(t, c)?.log_base.is_some() { -4133 } else { -4132 }))
        });
        on("Axis", "ScaleType", Put, |m, t, c| {
            m.value_axis(t, c)?;
            let logarithmic = match geometry::integer(one(c)?)? {
                -4132 => false,
                -4133 => true,
                _ => return Err(failed(c)),
            };
            m.change_axis(t, c, |axis| {
                axis.log_base = if logarithmic { axis.log_base.take().or_else(|| Some("10".into())) } else { None };
                Ok(())
            })
        });
        on("Axis", "LogBase", Get, |m, t, c| {
            no_args(c)?;
            let base = m.value_axis(t, c)?.log_base.ok_or_else(|| AutoError::excel(1004, "This scale has no log base."))?;
            base.trim().parse().map(AutoValue::R8).map_err(|_| failed(c))
        });
        on("Axis", "LogBase", Put, |m, t, c| {
            m.value_axis(t, c)?;
            let base = number(one(c)?)?;
            if !(2.0..=1000.0).contains(&base) {
                return Err(AutoError::excel(1004, "Parameter not valid"));
            }
            m.change_axis(t, c, |axis| {
                axis.log_base = Some(base.to_string());
                Ok(())
            })
        });

        on("Axis", "AxisBetweenCategories", Get, |m, t, c| {
            no_args(c)?;
            m.category_axis(t, c)?;
            let kind = Self::axis_key(t)?;
            m.real_chart(t, |chart| AutoValue::Bool(crossing(chart, kind).and_then(|axis| axis.cross_between.as_deref()) != Some("midCat")))
        });
        on("Axis", "AxisBetweenCategories", Put, |m, t, c| {
            m.category_axis(t, c)?;
            let between = geometry::boolean(one(c)?)?;
            m.change_crossing(t, c, |axis| axis.cross_between = Some(if between { "between" } else { "midCat" }.into()))
        });
        on("Axis", "Crosses", Get, |m, t, c| {
            no_args(c)?;
            let kind = Self::axis_key(t)?;
            m.axis_read(t, "Crosses", |_| ())?;
            m.real_chart(t, |chart| {
                let other = crossing(chart, kind);
                AutoValue::I4(match other.and_then(|axis| axis.crosses.as_deref()) {
                    _ if other.is_some_and(|axis| axis.crosses_at.is_some()) => CUSTOM as i32,
                    Some("max") => 2,
                    Some("min") => 4,
                    _ => AUTOMATIC as i32,
                })
            })
        });
        on("Axis", "Crosses", Put, |m, t, c| {
            m.axis_read(t, "Crosses", |_| ())?;
            let crosses = match geometry::integer(one(c)?)? {
                AUTOMATIC => None,
                2 => Some("max"),
                4 => Some("min"),
                // The place it has now is then a place of its own.
                CUSTOM => {
                    let now = number(&m.invoke_named(t, "CrossesAt", Get, &[])?)?;
                    let values = m.axis_read(t, "CrossesAt", |axis| axis.kind == "valAx")?;
                    return m.invoke_named(t, "CrossesAt", Put, &[AutoValue::R8(if values { now } else { now.max(1.) })]);
                }
                _ => return Err(failed(c)),
            };
            m.change_crossing(t, c, |axis| (axis.crosses, axis.crosses_at) = (crosses.map(Into::into), None))
        });
        on("Axis", "CrossesAt", Get, |m, t, c| {
            no_args(c)?;
            let kind = Self::axis_key(t)?;
            let values = m.axis_read(t, "CrossesAt", |axis| axis.kind == "valAx")?;
            let (at, place) = m.real_chart(t, |chart| {
                crossing(chart, kind).map_or((None, None), |axis| (axis.crosses_at.clone(), axis.crosses.clone()))
            })?;
            if let Some(at) = at.and_then(|at| at.trim().parse().ok()) {
                return Ok(AutoValue::R8(at));
            }
            if !values {
                return Ok(AutoValue::R8(match place.as_deref() {
                    Some("max") => m.category_names(t)?.len() as f64,
                    Some(_) => 1.,
                    None => 0.,
                }));
            }
            let scale = |name| m.invoke_named(t, name, Get, &[]).and_then(|value| number(&value));
            Ok(AutoValue::R8(match place.as_deref() {
                Some("max") => scale("MaximumScale")?,
                Some("min") => scale("MinimumScale")?,
                _ => 0_f64.max(scale("MinimumScale")?).min(scale("MaximumScale")?),
            }))
        });
        on("Axis", "CrossesAt", Put, |m, t, c| {
            let values = m.axis_read(t, "CrossesAt", |axis| axis.kind == "valAx")?;
            let at = number(one(c)?)?;
            if !values && at < 1. {
                return Err(method_failed(c));
            }
            if !at.is_finite() {
                return Err(failed(c));
            }
            m.change_crossing(t, c, |axis| (axis.crosses, axis.crosses_at) = (None, Some(at.to_string())))
        });

        for member in ["TickLabelSpacing", "TickMarkSpacing"] {
            on("Axis", member, Get, |m, t, c| {
                no_args(c)?;
                let axis = m.category_axis(t, c)?;
                // The number an automatic axis takes depends on the room for its labels; one is all of them.
                let skip = if c.member.name == "TickLabelSpacing" { axis.label_skip } else { axis.mark_skip };
                Ok(AutoValue::I4(skip.unwrap_or(1) as i32))
            });
            on("Axis", member, Put, |m, t, c| {
                m.category_axis(t, c)?;
                let skip = geometry::integer(one(c)?)?;
                let skip = if skip == AUTOMATIC { None } else { Some(u32::try_from(skip).ok().filter(|skip| (1..=31999).contains(skip)).ok_or_else(|| failed(c))?) };
                m.change_axis(t, c, |axis| {
                    *(if c.member.name == "TickLabelSpacing" { &mut axis.label_skip } else { &mut axis.mark_skip }) = skip;
                    Ok(())
                })
            });
        }
        on("Axis", "TickLabelSpacingIsAuto", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::Bool(m.category_axis(t, c)?.label_skip.is_none()))
        });
        on("Axis", "TickLabelSpacingIsAuto", Put, |m, t, c| {
            m.category_axis(t, c)?;
            let automatic = geometry::boolean(one(c)?)?;
            m.change_axis(t, c, |axis| {
                axis.label_skip = if automatic { None } else { axis.label_skip.or(Some(1)) };
                Ok(())
            })
        });

        on("Axis", "CategoryType", Get, |m, t, c| {
            no_args(c)?;
            let axis = m.category_axis(t, c)?;
            Ok(AutoValue::I4(match (axis.auto, axis.kind.as_str()) {
                (true, _) => AUTOMATIC as i32,
                (false, "dateAx") => 3,
                _ => 2,
            }))
        });
        on("Axis", "CategoryType", Put, |m, t, c| {
            let axis = m.category_axis(t, c)?;
            let auto = match (geometry::integer(one(c)?)?, axis.kind.as_str()) {
                (AUTOMATIC, _) => true,
                (2, "catAx") | (3, "dateAx") => false,
                (2 | 3, _) => return Err(AutoError::not_modelled(format!("{} that makes the other kind of axis", c.label()), OWNER)),
                _ => return Err(failed(c)),
            };
            m.change_axis(t, c, |axis| {
                axis.auto = auto;
                Ok(())
            })
        });
        for member in ["BaseUnit", "MajorUnitScale", "MinorUnitScale"] {
            on("Axis", member, Get, |m, t, c| {
                no_args(c)?;
                // Categories that are no dates count in days.
                let axis = m.category_axis(t, c)?;
                let unit = match c.member.name.as_str() {
                    "BaseUnit" => axis.base_unit,
                    "MajorUnitScale" => axis.major_time_unit,
                    _ => axis.minor_time_unit,
                };
                Ok(AutoValue::I4(unit.and_then(|unit| TIMES.iter().position(|known| *known == unit)).unwrap_or(0) as i32))
            });
            on("Axis", member, Put, |m, t, c| {
                m.date_axis(t, c)?;
                let unit = usize::try_from(geometry::integer(one(c)?)?).ok().and_then(|unit| TIMES.get(unit)).ok_or_else(|| failed(c))?;
                m.change_axis(t, c, |axis| {
                    let held = match c.member.name.as_str() {
                        "BaseUnit" => &mut axis.base_unit,
                        "MajorUnitScale" => &mut axis.major_time_unit,
                        _ => &mut axis.minor_time_unit,
                    };
                    *held = Some((*unit).to_owned());
                    Ok(())
                })
            });
        }
        on("Axis", "BaseUnitIsAuto", Get, |m, t, c| {
            no_args(c)?;
            let axis = m.category_axis(t, c)?;
            if axis.kind != "dateAx" && m.shown_days(t)?.is_none() {
                return Err(method_failed(c));
            }
            Ok(AutoValue::Bool(axis.base_unit.is_none()))
        });
        on("Axis", "BaseUnitIsAuto", Put, |m, t, c| {
            m.date_axis(t, c)?;
            let automatic = geometry::boolean(one(c)?)?;
            m.change_axis(t, c, |axis| {
                axis.base_unit = if automatic { None } else { axis.base_unit.take().or_else(|| Some("days".into())) };
                Ok(())
            })
        });

        on("Axis", "DisplayUnit", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(match m.value_axis(t, c)?.display_unit {
                None => NONE,
                Some(unit) => UNITS.iter().find(|known| known.1 == unit).map_or(CUSTOM, |known| known.0),
            } as i32))
        });
        on("Axis", "DisplayUnit", Put, |m, t, c| {
            let held = m.value_axis(t, c)?;
            let unit = match geometry::integer(one(c)?)? {
                NONE => None,
                CUSTOM => Some(held.display_unit.as_deref().map_or(1., unit_size).to_string()),
                value => Some(UNITS.iter().find(|known| known.0 == value).ok_or_else(|| failed(c))?.1.to_owned()),
            };
            m.put_display_unit(t, c, unit)
        });
        on("Axis", "DisplayUnitCustom", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::R8(m.value_axis(t, c)?.display_unit.as_deref().map_or(1., unit_size)))
        });
        on("Axis", "DisplayUnitCustom", Put, |m, t, c| {
            m.value_axis(t, c)?;
            let unit = number(one(c)?)?;
            if !unit.is_finite() || unit <= 0. {
                return Err(failed(c));
            }
            m.put_display_unit(t, c, Some(unit.to_string()))
        });
        on("Axis", "HasDisplayUnitLabel", Get, |m, t, c| {
            no_args(c)?;
            let axis = m.value_axis(t, c)?;
            Ok(AutoValue::Bool(axis.display_unit.is_some() && axis.display_unit_label))
        });
        on("Axis", "HasDisplayUnitLabel", Put, |m, t, c| {
            let (held, shown) = (m.value_axis(t, c)?, geometry::boolean(one(c)?)?);
            // Without a unit there is nothing to say, and Excel takes it.
            if held.display_unit.is_none() {
                return Ok(AutoValue::Empty);
            }
            m.change_axis(t, c, |axis| {
                axis.display_unit_label = shown;
                Ok(())
            })
        });
        on("Axis", "DisplayUnitLabel", Get, |m, t, c| {
            no_args(c)?;
            let axis = m.value_axis(t, c)?;
            if axis.display_unit.is_none() || !axis.display_unit_label {
                return Err(failed(c));
            }
            Ok(AutoValue::Object(object("DisplayUnitLabel", t.key.clone())))
        });
        for member in ["Text", "Caption"] {
            on("DisplayUnitLabel", member, Get, |m, t, c| {
                no_args(c)?;
                let axis = m.axis_read(t, "DisplayUnitLabel", Clone::clone)?;
                let unit = axis.display_unit.filter(|_| axis.display_unit_label).ok_or_else(|| AutoError::excel(424, "Object required"))?;
                Ok(AutoValue::text(&UNITS.iter().find(|known| known.1 == unit).map_or_else(|| format!("x {unit}"), |known| known.3.to_owned())))
            });
        }
        on("DisplayUnitLabel", "Delete", Method, |m, t, c| {
            no_args(c)?;
            m.change_axis(t, c, |axis| {
                axis.display_unit_label = false;
                Ok(())
            })?;
            Ok(AutoValue::Bool(true))
        });

        on("Axis", "CategoryNames", Get, |m, t, c| {
            no_args(c)?;
            m.category_axis(t, c)?;
            let series = m.first_series(t)?;
            m.invoke_named(&series, "XValues", Get, &[])
        });
        on("Axis", "CategoryNames", Put, |m, t, c| {
            m.category_axis(t, c)?;
            let series = m.first_series(t)?;
            m.invoke_named(&series, "XValues", Put, std::slice::from_ref(one(c)?))
        });
        on("Axis", "Type", Put, |m, t, c| {
            let kind = geometry::integer(one(c)?)?;
            if kind == i64::from(Self::axis_key(t)? % SECONDARY) { m.axis_read(t, "Type", |_| AutoValue::Empty) } else { Err(failed(c)) }
        });
        for class in ["AxisTitle", "TickLabels"] {
            on(class, "Name", Get, |m, t, c| {
                no_args(c)?;
                let what = if c.label().starts_with("AxisTitle") { "Text Axis" } else { "Axis" };
                let kind = Self::axis_key(t)?;
                m.axis_read(t, "Name", |_| ())?;
                // The value axis is the first one, and the category axis the second (Excel 16.0.20729).
                let number = match kind { 1 => 2, 2 => 1, 3 => 3, _ => return Err(AutoError::not_modelled(format!("{} of a secondary axis", c.label()), OWNER)) };
                Ok(AutoValue::text(&format!("{what} {number}")))
            });
        }
    }

    /// Changes the axis that a macro holds.
    pub(super) fn change_axis(&self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&mut ChartAxis) -> Result<(), AutoError>) -> Reply {
        let kind = Self::axis_key(target)?;
        self.change_chart(target, call, |chart| change(axis_mut(chart, kind).ok_or_else(|| failed(call))?))
    }

    /// Changes the axis that crosses the one a macro holds, which says where it does.
    fn change_crossing(&self, target: &ObjectRef, call: &Call<'_>, change: impl Fn(&mut ChartAxis)) -> Reply {
        let kind = Self::axis_key(target)?;
        self.change_chart(target, call, |chart| {
            let id = crossing(chart, kind).ok_or_else(|| failed(call))?.id;
            chart.axes.iter_mut().filter(|axis| axis.id == id).for_each(&change);
            Ok(())
        })
    }

    fn axis_where(&self, target: &ObjectRef, call: &Call<'_>, wanted: impl Fn(&ChartAxis) -> bool) -> Result<ChartAxis, AutoError> {
        Some(self.axis_read(target, &call.member.name, Clone::clone)?).filter(|axis| wanted(axis)).ok_or_else(|| method_failed(call))
    }

    fn value_axis(&self, target: &ObjectRef, call: &Call<'_>) -> Result<ChartAxis, AutoError> {
        self.axis_where(target, call, |axis| axis.kind == "valAx")
    }

    fn category_axis(&self, target: &ObjectRef, call: &Call<'_>) -> Result<ChartAxis, AutoError> {
        self.axis_where(target, call, category)
    }

    fn date_axis(&self, target: &ObjectRef, call: &Call<'_>) -> Result<ChartAxis, AutoError> {
        self.axis_where(target, call, |axis| axis.kind == "dateAx")
    }

    fn put_display_unit(&self, target: &ObjectRef, call: &Call<'_>, unit: Option<String>) -> Reply {
        self.change_axis(target, call, |axis| {
            // An axis that begins to count in a unit says so.
            axis.display_unit_label = unit.is_some() && (axis.display_unit.is_none() || axis.display_unit_label);
            axis.display_unit.clone_from(&unit);
            Ok(())
        })
    }

    /// The first series that the axis belongs to.
    fn first_series(&self, target: &ObjectRef) -> Result<ObjectRef, AutoError> {
        let kind = Self::axis_key(target)?;
        let (part, (workbook, sheet, _)) = (Self::chart_token(target)?, Self::report_key(target)?);
        let place = self.real_chart(target, |chart| {
            let id = axis_of(chart, kind)?.id;
            let mut before = 0;
            for plot in &chart.plots {
                if plot.axis_ids.contains(&id) && !plot.series.is_empty() {
                    return Some(before + 1);
                }
                before += plot.series.len();
            }
            None
        })?.ok_or_else(|| AutoError::excel(1004, "Unable to get the CategoryNames property of the Axis class"))?;
        let all = object("FullSeriesCollection", ObjectKey::Report { workbook, sheet, item: ReportItem::FullSeriesCollection(part) });
        match self.invoke_named(&all, "Item", Method, &[AutoValue::I4(place as i32)])? {
            AutoValue::Object(series) => Ok(series),
            _ => Err(geometry::type_mismatch()),
        }
    }

    fn category_names(&self, target: &ObjectRef) -> Result<Vec<AutoValue>, AutoError> {
        match self.invoke_named(&self.first_series(target)?, "XValues", Get, &[])? {
            AutoValue::Array(names) => Ok(names.values.to_vec()),
            _ => Ok(Vec::new()),
        }
    }
}

/// How many one display unit is.
fn unit_size(unit: &str) -> f64 {
    UNITS.iter().find(|known| known.1 == unit).map_or_else(|| unit.trim().parse().unwrap_or(1.), |known| known.2)
}
