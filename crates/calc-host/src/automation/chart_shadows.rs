//! The shadows of a chart's parts (`Format.Shadow` and the older `Shadow`), and the lines from the labels of a series to
//! its points (dc-3zb90). The facts of a shadow are those of a shape's ([`super::shape_looks`]).
use super::chart_elements::{change_paint, paint_of};
use super::chart_fills::token_of;
use super::chart_groups::{OWNER, series_mut};
use super::chart_parts::one;
use super::drawing_facts::{transparency, with_transparency};
use super::ownership::class_name;
use super::report::report;
use super::report_draw::number;
use super::shape_looks::{THEME, base, brightness, changed_shadow, new_shadow, shadow_fact, tint, with_brightness, with_tint};
use super::*;
use InvokeKind::{Get, Method, Put};
use calc_doc_model::{Chart, ChartPaint, ShapeColour, ShapeShadow};
use calc_object_model::{ChartElement, ElementFace, Handler, Paint, PaintLevel, ReportItem};

/// What throws a shadow.
#[derive(Clone, Copy)]
enum Thrower {
    Paint(Paint),
    Element(ChartElement),
}

/// The first shadow of a part of a chart: a shape's, without a place it is measured from.
fn first_shadow() -> ShapeShadow {
    ShapeShadow { align: None, ..new_shadow() }
}

/// The shadow of the older `Shadow = True`: hard, to the right and down.
fn old_shadow() -> ShapeShadow {
    ShapeShadow { blur: 0, distance: 35_921, align: Some("br".into()), rotate_with_shape: true, ..new_shadow() }
}

fn shadow_of(chart: &Chart, thrower: Thrower) -> Option<&ShapeShadow> {
    match thrower {
        Thrower::Element(element) => paint_of(chart, element)?.shadow.as_ref(),
        Thrower::Paint(Paint::Area) => chart.area_paint.shadow.as_ref(),
        Thrower::Paint(Paint::Plot) => chart.plot_paint.shadow.as_ref(),
        Thrower::Paint(Paint::Series(key) | Paint::Point(key, _)) => {
            let place = WorkbookAutomation::series_place(chart, key).ok()?;
            let series = chart.plots.iter().flat_map(|plot| &plot.series).nth(place)?;
            let own = match thrower {
                Thrower::Paint(Paint::Point(_, point)) => series.points.iter().find(|(at, _)| *at == point),
                _ => None,
            };
            own.map_or(&series.paint, |(_, own)| own).shadow.as_ref()
        }
    }
}

fn put_shadow(chart: &mut Chart, thrower: Thrower, shadow: Option<&ShapeShadow>) -> Result<(), AutoError> {
    let put = |paint: &mut ChartPaint| paint.shadow = shadow.cloned();
    match thrower {
        Thrower::Element(element) => return change_paint(chart, element, put),
        Thrower::Paint(Paint::Area) => put(&mut chart.area_paint),
        Thrower::Paint(Paint::Plot) => put(&mut chart.plot_paint),
        Thrower::Paint(Paint::Series(key)) => {
            let series = series_mut(chart, key)?;
            put(&mut series.paint);
            series.points.iter_mut().for_each(|(_, own)| put(own));
        }
        Thrower::Paint(Paint::Point(key, point)) => {
            let series = series_mut(chart, key)?;
            if !series.points.iter().any(|(at, _)| *at == point) {
                series.points.push((point, ChartPaint::default()));
                series.points.sort_by_key(|(at, _)| *at);
            }
            series.points.iter_mut().filter(|(at, _)| *at == point).for_each(|(_, own)| put(own));
        }
    }
    Ok(())
}

impl WorkbookAutomation {
    pub(super) fn register_chart_shadows(handlers: &mut Handlers<Self>) {
        let mut on = |interface: &str, member: &str, kind, handler: Handler<Self>| {
            handlers.on(interface, member, kind, handler);
        };
        for class in ["ChartArea", "ChartTitle", "AxisTitle", "Legend", "DataLabels", "DataLabel", "Series", "Point"] {
            on(class, "Shadow", Get, |m, t, c| {
                no_args(c)?;
                let thrower = m.thrower(t)?;
                m.real_chart(t, |chart| AutoValue::Bool(shadow_of(chart, thrower).is_some()))
            });
            on(class, "Shadow", Put, |m, t, c| {
                let (thrower, on) = (m.thrower(t)?, geometry::boolean(one(c)?)?);
                if m.real_chart(t, |chart| shadow_of(chart, thrower).is_some())? == on {
                    return Ok(AutoValue::Empty);
                }
                m.change_chart(t, c, |chart| put_shadow(chart, thrower, on.then(old_shadow).as_ref()))
            });
        }

        on("Series", "LeaderLines", Get, |m, t, c| {
            no_args(c)?;
            let key = Self::held_series(t)?;
            if !matches!(m.invoke_named(t, "HasLeaderLines", Get, &[])?, AutoValue::Bool(true)) {
                return Err(AutoError::excel(-2147024809, "Parameter not valid"));
            }
            let (part, (workbook, sheet, _)) = (Self::chart_token(t)?, Self::report_key(t)?);
            Ok(report(workbook, sheet, "LeaderLines", ReportItem::ChartElement(part, ChartElement::LeaderLines(key), ElementFace::Itself)))
        });
        // `chart_element_member` answers these.
        for member in ["Format", "Border"] {
            on("LeaderLines", member, Get, |_, _, _| Err(geometry::type_mismatch()));
        }
        on("LeaderLines", "Delete", Method, |_, _, _| Err(geometry::type_mismatch()));
    }

    /// `LeaderLines.Delete`: the labels stay.
    pub(super) fn delete_leader_lines(&self, target: &ObjectRef, call: &Call<'_>, key: u32) -> Reply {
        no_args(call)?;
        self.element_shown(target)?;
        self.change_chart(target, call, |chart| {
            if let Some(labels) = &mut series_mut(chart, key)?.labels {
                (labels.leaders, labels.leader_paint) = (false, ChartPaint::default());
            }
            Ok(())
        })?;
        Ok(AutoValue::Bool(true))
    }

    /// The part of the chart whose shadow it is.
    fn thrower(&self, target: &ObjectRef) -> Result<Thrower, AutoError> {
        let ObjectKey::Report { item, .. } = &target.key else { return Err(geometry::type_mismatch()) };
        Ok(match item {
            ReportItem::ChartPaint(_, paint, _) => Thrower::Paint(*paint),
            ReportItem::Series(_, key) => Thrower::Paint(Paint::Series(*key)),
            ReportItem::Point(_, key, point) => Thrower::Paint(Paint::Point(*key, *point)),
            _ => {
                self.element_shown(target)?;
                Thrower::Element(Self::element_of(target).ok_or_else(geometry::type_mismatch)?)
            }
        })
    }

    /// The members of `Format.Shadow` and of its color.
    pub(super) fn chart_shadow_member(&self, target: &ObjectRef, call: &Call<'_>) -> Option<Reply> {
        let ObjectKey::Report { item, .. } = &target.key else { return None };
        let (class, member) = (class_name(target), call.member.name.as_str());
        if matches!(member, "Application" | "Creator" | "Parent") {
            return None;
        }
        let ours = match item {
            ReportItem::ChartPaint(_, _, level) => class == "ChartFormat" && member == "Shadow" || matches!(level, PaintLevel::Shadow | PaintLevel::ShadowColor),
            ReportItem::ChartElement(_, _, face) => class == "ChartFormat" && member == "Shadow" || matches!(face, ElementFace::Shadow | ElementFace::ShadowColor),
            _ => false,
        };
        ours.then(|| self.shadow_member(target, call, (class, member, call.member.invoke)))
    }

    fn shadow_child(&self, target: &ObjectRef, call: &Call<'_>, class: &'static str, color: bool) -> Reply {
        no_args(call)?;
        match self.thrower(target)? {
            Thrower::Paint(paint) => self.paint_child(target, paint, if color { PaintLevel::ShadowColor } else { PaintLevel::Shadow }, class),
            Thrower::Element(_) => self.element_face(target, class, if color { ElementFace::ShadowColor } else { ElementFace::Shadow }),
        }
    }

    fn shadow_member(&self, target: &ObjectRef, call: &Call<'_>, (class, member, kind): (&str, &str, InvokeKind)) -> Reply {
        match (class, member, kind) {
            ("ChartFormat", _, Get) => return self.shadow_child(target, call, "ShadowFormat", false),
            ("ShadowFormat", "ForeColor", Get) => return self.shadow_child(target, call, "ColorFormat", true),
            ("ShadowFormat", "IncrementOffsetX" | "IncrementOffsetY", Method) => {
                let side = &member["Increment".len()..];
                let now = number(&self.invoke_named(target, side, Get, &[])?)? + number(one(call)?)?;
                return self.invoke_named(target, side, Put, &[AutoValue::R4(now as f32)]);
            }
            _ => {}
        }
        let thrower = self.thrower(target)?;
        let held = self.real_chart(target, |chart| shadow_of(chart, thrower).cloned())?;
        let put = |shadow: Option<ShapeShadow>| self.change_chart(target, call, |chart| put_shadow(chart, thrower, shadow.as_ref()));
        if class == "ShadowFormat" {
            if kind == Get {
                no_args(call)?;
                // msoTriStateMixed: whether the shadow shows through is not told of a chart.
                return Ok(if member == "Obscured" { AutoValue::I4(-2) } else { shadow_fact(member, held.as_ref()) });
            }
            if member == "Visible" {
                // Excel 16.0.20729: False leaves the shadow as it is. True puts it back in its usual place, in its color.
                if geometry::integer(one(call)?)? == 0 {
                    return Ok(AutoValue::Empty);
                }
                return put(Some(ShapeShadow { colour: held.map_or(ShapeColour::Rgb(0), |held| held.colour), ..first_shadow() }));
            }
            return changed_shadow(call, Some(held.unwrap_or_else(first_shadow)))?.map_or(Ok(AutoValue::Empty), put);
        }
        let shadow = held.clone().unwrap_or_else(first_shadow);
        let colour = &shadow.colour;
        let bad = || AutoError::excel(-2147024809, "The specified value is out of range.");
        let share = || number(one(call)?).and_then(|by| if (-1.0..=1.0).contains(&by) { Ok(by) } else { Err(bad()) });
        let paint = |fresh: ShapeColour| {
            // The other color is as clear as the one before.
            let clear = transparency(colour);
            let colour = if clear > 0. && transparency(&fresh) == 0. { with_transparency(fresh, clear) } else { fresh };
            put(Some(ShapeShadow { colour, ..shadow.clone() }))
        };
        if kind == Get {
            no_args(call)?;
            if held.is_none() {
                return Ok(match member {
                    "RGB" => AutoValue::I4(i32::MIN),
                    "ObjectThemeColor" | "Type" => AutoValue::I4(-2),
                    _ => AutoValue::R4(super::shape_styles::UNSET),
                });
            }
            let theme = match base(colour) {
                ShapeColour::Scheme(name) => THEME.iter().find(|(_, known)| known == name).map(|(number, _)| *number as i32),
                _ => None,
            };
            return Ok(match member {
                "RGB" => AutoValue::I4(self.chart_shows(target, &token_of(colour))?.unwrap_or(0)),
                "ObjectThemeColor" => AutoValue::I4(theme.unwrap_or(0)),
                "Type" => AutoValue::I4(if theme.is_some() { 2 } else { 1 }),
                "Brightness" => AutoValue::R4(brightness(colour) as f32),
                "TintAndShade" => AutoValue::R4(tint(colour) as f32),
                _ => return Err(AutoError::not_modelled(format!("{} of a chart", call.label()), OWNER)),
            });
        }
        match member {
            "RGB" => {
                let asked = u32::try_from(geometry::integer(one(call)?)?).ok().filter(|color| *color <= 0xFF_FF_FF).ok_or_else(bad)?;
                paint(ShapeColour::Rgb((asked & 0xFF) << 16 | asked & 0xFF00 | asked >> 16))
            }
            "ObjectThemeColor" => {
                let asked = geometry::integer(one(call)?)?;
                let theme = ShapeColour::Scheme(THEME.iter().find(|(number, _)| *number == asked).ok_or_else(bad)?.1.to_owned());
                // Excel keeps what the theme shows now, not the theme's color.
                let shown = self.chart_shows(target, &token_of(&theme))?.unwrap_or(0) as u32;
                paint(ShapeColour::Rgb((shown & 0xFF) << 16 | shown & 0xFF00 | shown >> 16))
            }
            "Brightness" => paint(with_brightness(colour, share()?)),
            "TintAndShade" => paint(with_tint(colour, share()?)),
            _ => Err(AutoError::not_modelled(format!("{} of a chart", call.label()), OWNER)),
        }
    }
}
