//! The fill and the outline of a chart's parts as `Format.Fill` and `Format.Line` say them (dc-3zb90): colors of the
//! theme with their brightness, transparency, and the parts that look as the chart's style says. Such a part answers the
//! color it shows, no theme color, and a transparency that is no number (Excel 16.0.20729).
use super::chart_groups::{OWNER, series_mut};
use super::chart_parts::one;
use super::drawing_facts::{transparency, with_transparency};
use super::ownership::class_name;
use super::report_draw::number;
use super::shape_looks::{THEME, base, brightness, tint, with_brightness, with_tint};
use super::*;
use InvokeKind::{Get, Method, Put};
use calc_doc_model::{Chart, ChartPaint, ShapeColour};
use calc_object_model::{ElementFace, Paint, PaintLevel, ReportItem};

/// In the place of a color: no line.
const NO_LINE: &str = "-";

/// What a number answers that a chart's style decides.
const UNSTATED: f32 = i32::MIN as f32;

/// A color as a chart holds it: `RRGGBB` or a name of the theme, then `+name=value` for each change of it.
pub(super) fn colour_of(token: &str) -> ShapeColour {
    let mut parts = token.split('+');
    let name = parts.next().unwrap_or_default();
    let plain = if name.len() == 6 && name.bytes().all(|b| b.is_ascii_hexdigit()) {
        ShapeColour::Rgb(u32::from_str_radix(name, 16).unwrap_or(0))
    } else {
        ShapeColour::Scheme(name.to_owned())
    };
    let changes: Vec<_> = parts.filter_map(|part| part.split_once('=')).filter_map(|(name, value)| Some((name.to_owned(), value.parse().ok()?))).collect();
    if changes.is_empty() { plain } else { ShapeColour::Modified(Box::new(plain), changes) }
}

pub(super) fn token_of(colour: &ShapeColour) -> String {
    match colour {
        ShapeColour::Rgb(rgb) => format!("{rgb:06X}"),
        ShapeColour::Scheme(name) => name.clone(),
        ShapeColour::Modified(base, changes) => {
            changes.iter().fold(token_of(base), |text, (name, value)| format!("{text}+{name}={value}"))
        }
    }
}

/// One side of a part: its color, or none, and whether the chart's style says so.
#[derive(Clone, Debug, Default, PartialEq)]
struct Face {
    color: Option<String>,
    gradient: bool,
    pattern: bool,
    none: bool,
    alpha: Option<u32>,
}

impl Face {
    fn fill(own: Option<&String>, paint: &ChartPaint) -> Self {
        Self {
            // Of a gradient the color it says first.
            color: own.or_else(|| paint.gradient.as_ref().map_or(paint.fill.as_ref(), |gradient| gradient.stops.first()?.1.as_ref())).cloned(),
            pattern: own.is_none() && paint.gradient.as_ref().is_some_and(|gradient| gradient.pattern.is_some()),
            gradient: paint.gradient.is_some() && own.is_none(),
            none: paint.no_fill && own.is_none(),
            alpha: paint.alpha,
        }
    }

    fn line(border: &calc_doc_model::ChartBorder, paint: &ChartPaint) -> Self {
        let stated = *border != calc_doc_model::ChartBorder::default();
        Self {
            color: if stated { border.color.clone() } else { paint.line.clone() },
            none: if stated { border.none } else { paint.no_line },
            ..Self::default()
        }
    }

    fn says_nothing(&self) -> bool {
        self.color.is_none() && !self.none && !self.gradient
    }
}

fn face(chart: &Chart, paint: Paint, line: bool) -> Option<Face> {
    let of = |fill: &Option<String>, own: &ChartPaint, border: &calc_doc_model::ChartBorder| {
        if line { Face::line(border, own) } else { Face::fill(fill.as_ref(), own) }
    };
    Some(match paint {
        Paint::Area => of(&chart.area_fill, &chart.area_paint, &chart.area_border),
        Paint::Plot => of(&chart.plot_fill, &chart.plot_paint, &chart.plot_border),
        Paint::Series(key) | Paint::Point(key, _) => {
            let place = WorkbookAutomation::series_place(chart, key).ok()?;
            let series = chart.plots.iter().flat_map(|plot| &plot.series).nth(place)?;
            let own = match paint {
                Paint::Point(_, point) => series.points.iter().find(|(at, _)| *at == point).map(|(_, own)| own),
                _ => None,
            };
            // A pie shows no color of the series: it answers as its first slice.
            let slices = chart.plots.iter().any(|plot| matches!(plot.kind.as_str(), "pieChart" | "doughnutChart"));
            let own = own.or_else(|| series.points.first().filter(|_| slices && matches!(paint, Paint::Series(_)) && !line && series.fill.is_none()).map(|(_, own)| own));
            match own.map(|own| of(&None, own, &Default::default())).filter(|own| !own.says_nothing()) {
                Some(own) => own,
                None => of(&series.fill, &series.paint, &series.line),
            }
        }
    })
}

/// Gives one side of a part a color, or none.
fn put_face(chart: &mut Chart, paint: Paint, line: bool, color: Option<&str>) -> Result<(), AutoError> {
    let color = color.map(str::to_owned);
    let fill = |own: &mut ChartPaint| {
        own.no_fill = color.is_none();
        own.alpha = color.as_deref().and_then(|color| color.split('+').find_map(|part| part.strip_prefix("alpha=")?.parse().ok()));
        (own.fill, own.gradient) = (color.clone(), None);
    };
    let outline = |own: &mut ChartPaint, border: &mut calc_doc_model::ChartBorder| {
        (own.line, own.no_line) = (color.clone(), color.is_none());
        (border.color, border.none) = (color.clone(), color.is_none());
        border.width = border.width.or(own.width);
        border.dash = border.dash.take().or_else(|| own.dash.clone());
    };
    let (held, own, border) = match paint {
        Paint::Area => (&mut chart.area_fill, &mut chart.area_paint, &mut chart.area_border),
        Paint::Plot => (&mut chart.plot_fill, &mut chart.plot_paint, &mut chart.plot_border),
        Paint::Series(key) => {
            let series = series_mut(chart, key)?;
            (&mut series.fill, &mut series.paint, &mut series.line)
        }
        Paint::Point(key, point) => {
            let points = &mut series_mut(chart, key)?.points;
            let at = points.iter().position(|(at, _)| *at == point).unwrap_or_else(|| {
                points.push((point, ChartPaint::default()));
                points.len() - 1
            });
            let own = &mut points[at].1;
            if line { outline(own, &mut Default::default()) } else { fill(own) }
            points.sort_by_key(|(at, _)| *at);
            return Ok(());
        }
    };
    if line {
        outline(own, border);
    } else {
        fill(own);
        held.clone_from(&color);
    }
    Ok(())
}

impl WorkbookAutomation {
    /// The color that `token` shows with the workbook's theme.
    pub(super) fn chart_shows(&self, target: &ObjectRef, token: &str) -> Result<Option<i32>, AutoError> {
        self.read_host(target, |session, _, _| {
            Ok(crate::shape_colour::resolve(&colour_of(token), session.host().theme_colours())
                .and_then(|shown| super::chart_format::bgr(&format!("{:06X}", shown.rgb))))
        })
    }

    /// The members of a fill or an outline of a series, a point, the chart area or the plot area, and of the color in it.
    pub(super) fn chart_fill_member(&self, target: &ObjectRef, call: &Call<'_>) -> Option<Reply> {
        let ObjectKey::Report { item, .. } = &target.key else { return None };
        let (class, member, kind) = (class_name(target), call.member.name.as_str(), call.member.invoke);
        if let ReportItem::ChartElement(_, element, ElementFace::Line) = item {
            if kind == Get && !matches!(element, calc_object_model::ChartElement::Group(..)) && matches!((class, member), ("LineFormat", "Visible" | "Weight" | "Transparency") | ("ColorFormat", "RGB" | "Brightness" | "TintAndShade" | "ObjectThemeColor")) {
                // No line, or one that fades: the style's own look answers nothing.
                match self.element_tokens(target) {
                    Ok((Some(held), Some(plain))) if held == plain && (held == NO_LINE || held.starts_with("gradient:")) => {
                        return Some(no_args(call).map(|()| match member {
                            "Visible" => AutoValue::I4(-1),
                            "RGB" => AutoValue::I4(0),
                            "ObjectThemeColor" => AutoValue::I4(-2),
                            "Weight" if held != NO_LINE => return self.chart_line_get(target, call).unwrap_or(AutoValue::R4(0.75)),
                            "Weight" | "Transparency" => AutoValue::R4(UNSTATED),
                            _ => AutoValue::R4(0.),
                        }));
                    }
                    Ok(_) => {}
                    Err(error) => return Some(Err(error)),
                }
            }
            return match (class, member, kind) {
                ("LineFormat", "Transparency", Get) => Some(no_args(call).and_then(|()| {
                    // What the style says has none.
                    let (held, plain) = self.element_tokens(target)?;
                    Ok(AutoValue::R4(if held.is_none() || held == plain || plain.is_none() && held.as_deref() == Some("tx1+lumMod=5000+lumOff=95000") { UNSTATED } else { held.map_or(0., |token| transparency(&colour_of(&token))) as f32 }))
                })),
                ("ColorFormat", "Brightness" | "TintAndShade" | "ObjectThemeColor", Get) => Some(no_args(call).and_then(|()| {
                    let border = self.element_tokens(target)?.0;
                    let colour = border.as_deref().filter(|token| *token != NO_LINE).map(colour_of);
                    Ok(match (member, colour) {
                        ("ObjectThemeColor", None) => AutoValue::I4(-2),
                        ("ObjectThemeColor", _) => AutoValue::I4(0),
                        ("Brightness", Some(colour)) => AutoValue::R4(brightness(&colour) as f32),
                        _ => AutoValue::R4(0.),
                    })
                })),
                _ => None,
            };
        }
        if class == "Interior" && member == "Color" && kind == Get {
            let hidden = Self::paint_of(target).map(|paint| self.real_chart(target, |chart| face(chart, paint, false).is_some_and(|face| face.none)));
            return match hidden? {
                Ok(true) => Some(no_args(call).map(|()| AutoValue::I4(super::chart_elements::NO_COLOR))),
                Ok(false) => None,
                Err(error) => Some(Err(error)),
            };
        }
        if class == "Interior" && matches!(member, "ColorIndex" | "Pattern") {
            return Self::paint_of(target).map(|paint| self.interior_index(target, call, paint));
        }
        let ReportItem::ChartPaint(_, paint, level) = item else { return None };
        match (class, member, kind) {
            ("FillFormat", "GradientStops", Get) => {
                return Some(self.gradient_places(target, *paint).and_then(|_| self.paint_side(target, call, *paint, PaintLevel::Stops, "GradientStops")));
            }
            ("GradientStops", "Count", Get) => return Some(no_args(call).and_then(|()| self.gradient_places(target, *paint)).map(|count| AutoValue::I4(count as i32))),
            ("GradientStops", _, _) if !matches!(member, "Application" | "Parent" | "Creator") => {
                return Some(Err(AutoError::not_modelled(format!("{} of a chart", call.label()), OWNER)));
            }
            _ => {}
        }
        let (paint, line) = (*paint, matches!(level, PaintLevel::Line | PaintLevel::LineColor));
        if !matches!(
            (class, member),
            ("ColorFormat", "RGB" | "Brightness" | "TintAndShade" | "ObjectThemeColor" | "Type" | "SchemeColor")
                | ("FillFormat", "Visible" | "Transparency" | "Solid" | "Type") | ("LineFormat", "Transparency")
        ) && !(class == "LineFormat" && matches!(member, "Visible" | "Weight") && kind == Get)
            && !(class == "LineFormat" && matches!(member, "Weight" | "DashStyle" | "Visible") && matches!(paint, Paint::Point(..)))
        {
            return None;
        }
        Some(self.face_member(target, call, paint, line, (class, member, kind)))
    }

    /// The width and the dashes of a point's line: its own, or those of its series.
    fn point_line(&self, target: &ObjectRef, paint: Paint) -> Result<(Option<u32>, Option<String>), AutoError> {
        self.real_chart(target, |chart| {
            let Paint::Point(key, point) = paint else { return None };
            let place = Self::series_place(chart, key).ok()?;
            let series = chart.plots.iter().flat_map(|plot| &plot.series).nth(place)?;
            let own = series.points.iter().find(|(at, own)| *at == point && (own.line.is_some() || own.width.is_some() || own.no_line));
            Some(own.map_or_else(|| (series.line.width.or(series.paint.width), series.line.dash.clone().or_else(|| series.paint.dash.clone())), |(_, own)| (own.width, own.dash.clone())))
        })?.ok_or_else(geometry::type_mismatch)
    }

    fn paint_side(&self, target: &ObjectRef, call: &Call<'_>, paint: Paint, level: PaintLevel, class: &'static str) -> Reply {
        no_args(call)?;
        self.paint_child(target, paint, level, class)
    }

    /// How many places the gradient of a part has.
    fn gradient_places(&self, target: &ObjectRef, paint: Paint) -> Result<usize, AutoError> {
        self.real_chart(target, |chart| {
            let of = |paint: &ChartPaint, own: bool| if own { None } else { paint.gradient.as_ref().filter(|gradient| gradient.pattern.is_none()).map(|gradient| gradient.stops.len()) };
            match paint {
                Paint::Area => of(&chart.area_paint, chart.area_fill.is_some()),
                Paint::Plot => of(&chart.plot_paint, chart.plot_fill.is_some()),
                Paint::Series(key) | Paint::Point(key, _) => {
                    let place = Self::series_place(chart, key).ok()?;
                    let series = chart.plots.iter().flat_map(|plot| &plot.series).nth(place)?;
                    let point = match paint {
                        Paint::Point(_, point) => series.points.iter().find(|(at, own)| *at == point && (own.gradient.is_some() || own.fill.is_some())),
                        // A pie answers as its first slice.
                        _ => series.points.first().filter(|_| series.fill.is_none() && series.paint.gradient.is_none()),
                    };
                    point.map_or_else(|| of(&series.paint, series.fill.is_some()), |(_, own)| of(own, false))
                }
            }
        })?.ok_or_else(|| AutoError::excel(-2147024809, "The specified value is out of range."))
    }

    /// The color the line of a part of a chart is given, and the one its style gives it.
    fn element_tokens(&self, target: &ObjectRef) -> Result<(Option<String>, Option<String>), AutoError> {
        let element = Self::element_of(target).ok_or_else(geometry::type_mismatch)?;
        self.element_shown(target)?;
        use calc_object_model::ChartElement;
        let token = |chart: &Chart| {
            let of = |paint: &ChartPaint, own: Option<&String>| if paint.no_line { Some(NO_LINE.to_owned()) } else { own.or(paint.line.as_ref()).cloned() };
            match element {
                ChartElement::Axis(kind) => super::chart_axes::axis_of(chart, kind).and_then(|axis| {
                    if axis.line_hidden { Some(NO_LINE.to_owned()) } else { of(&axis.paint, axis.line_color.as_ref()) }
                }),
                ChartElement::Gridlines(kind, minor) => super::chart_axes::axis_of(chart, kind).and_then(|axis| {
                    of(if minor { axis.minor_gridlines.as_ref()? } else { axis.major_gridlines.as_ref()? }, axis.major_gridline_color.as_ref().filter(|_| !minor))
                }),
                _ => super::chart_elements::frame_of(chart, element).and_then(|paint| of(paint, None)),
            }
        };
        self.real_chart(target, |chart| {
            let plain = token(&crate::chart_styles::plain(chart));
            (token(chart).or_else(|| plain.clone()), plain)
        })
    }

    /// `Interior.ColorIndex` and `Interior.Pattern` of a series, a point, the chart area or the plot area.
    fn interior_index(&self, target: &ObjectRef, call: &Call<'_>, paint: Paint) -> Reply {
        let index = call.member.name == "ColorIndex";
        let (held, plain) = self.real_chart(target, |chart| Some((face(chart, paint, false)?, face(&crate::chart_styles::plain(chart), paint, false))))?
            .ok_or_else(|| AutoError::excel(424, "Object required"))?;
        let automatic = held.says_nothing() || plain.as_ref() == Some(&held);
        if call.member.invoke == Get {
            no_args(call)?;
            return Ok(AutoValue::I4(match (automatic, held.none) {
                (true, _) => -4105,
                // Without a pattern a part still knows its color, and says that it is solid (Excel 16.0.20729).
                (_, true) if !index && held.color.is_some() => 1,
                (_, true) => -4142,
                _ if index => {
                    let AutoValue::I4(bgr) = self.paint_color(target, call, paint)? else { return Err(geometry::type_mismatch()) };
                    super::chart_format::palette_index(&format!("{:02X}{:02X}{:02X}", bgr & 0xFF, bgr >> 8 & 0xFF, bgr >> 16 & 0xFF))?
                }
                _ => 1,
            }));
        }
        let asked = geometry::integer(one(call)?)?;
        let color = match asked {
            -4142 => None,
            -4105 => {
                return self.change_chart(target, call, |chart| {
                    let own = plain.as_ref();
                    if own.is_some_and(|own| own.none) {
                        return put_face(chart, paint, false, None);
                    }
                    put_face(chart, paint, false, own.and_then(|own| own.color.as_deref()))?;
                    // Without a color of the style nothing is said, and that is not the same as no fill.
                    if own.is_none_or(|own| own.color.is_none()) {
                        match paint {
                            Paint::Area => chart.area_paint.no_fill = false,
                            Paint::Plot => chart.plot_paint.no_fill = false,
                            Paint::Series(key) => series_mut(chart, key)?.paint.no_fill = false,
                            Paint::Point(key, point) => series_mut(chart, key)?.points.iter_mut().filter(|(at, _)| *at == point).for_each(|(_, own)| own.no_fill = false),
                        }
                    }
                    Ok(())
                });
            }
            1 if !index && !held.none => return Ok(AutoValue::Empty),
            1 if !index => held.color.clone().or_else(|| Some("FFFFFF".to_owned())),
            asked if index => Some(super::chart_elements::palette_color(asked).ok_or_else(|| AutoError::excel(1004, "Unable to set the ColorIndex property of the Interior class"))?),
            _ => return Err(AutoError::not_modelled(format!("{} of a chart other than solid or none", call.label()), OWNER)),
        };
        // `Pattern = xlNone` hides the color and keeps it.
        let kept = if asked == -4142 && !index { held.color.clone().map_or_else(|| self.shown_token(target), |color| Ok(Some(color)))? } else { None };
        self.change_chart(target, call, |chart| {
            put_face(chart, paint, false, color.as_deref())?;
            if let Some(kept) = &kept {
                let own = match paint {
                    Paint::Area => &mut chart.area_paint,
                    Paint::Plot => &mut chart.plot_paint,
                    Paint::Series(key) => &mut series_mut(chart, key)?.paint,
                    Paint::Point(key, point) => &mut series_mut(chart, key)?.points.iter_mut().find(|(at, _)| *at == point).ok_or_else(geometry::type_mismatch)?.1,
                };
                own.fill = Some(kept.clone());
            }
            Ok(())
        })
    }

    /// The color that a part shows, as a chart holds it.
    fn shown_token(&self, target: &ObjectRef) -> Result<Option<String>, AutoError> {
        let bgr = geometry::integer(&self.invoke_named(target, "Color", Get, &[])?)?;
        Ok((bgr >= 0).then(|| format!("{:02X}{:02X}{:02X}", bgr & 0xFF, bgr >> 8 & 0xFF, bgr >> 16 & 0xFF)))
    }

    fn face_member(&self, target: &ObjectRef, call: &Call<'_>, paint: Paint, line: bool, (class, member, kind): (&str, &str, InvokeKind)) -> Reply {
        let (held, styled, lines) = self.real_chart(target, |chart| {
            let held = face(chart, paint, line)?;
            let plain = crate::chart_styles::plain(chart);
            // A line of a chart of lines has no fill, and a bar no outline, that the style does not say.
            let lines = match paint {
                Paint::Series(key) | Paint::Point(key, _) => {
                    let place = Self::series_place(chart, key).ok()?;
                    let (plot, _) = Self::series_location(chart, place).ok()?;
                    let kind = chart.plots[plot].kind.as_str();
                    Some(matches!(kind, "lineChart" | "scatterChart" | "radarChart" | "stockChart"))
                }
                _ => None,
            };
            let plain = face(&plain, paint, line);
            let styled = held.says_nothing() || plain.as_ref().is_some_and(|plain| *plain == held);
            // What the chart leaves out is what its style says.
            let held = if held.says_nothing() && matches!(paint, Paint::Area | Paint::Plot) { plain.unwrap_or(held) } else { held };
            Some((held, styled, lines))
        })?.ok_or_else(|| AutoError::excel(424, "Object required"))?;
        // Nothing to tell of: no color of its own and none that shows.
        let absent = held.none || held.pattern || held.says_nothing() && lines.is_some_and(|lines| lines != line) || held.says_nothing() && lines.is_none() && line;
        let put = |color: Option<&ShapeColour>| {
            let token = color.map(token_of);
            self.change_chart(target, call, |chart| put_face(chart, paint, line, token.as_deref()))
        };
        // The color to change: what is stated, or else what shows.
        let shown = || -> Result<ShapeColour, AutoError> {
            match &held.color {
                Some(token) => {
                    let colour = colour_of(token);
                    Ok(match held.alpha {
                        Some(alpha) if transparency(&colour) == 0. => with_transparency(colour, 1. - f64::from(alpha) / 100_000.),
                        _ => colour,
                    })
                }
                None if held.none && lines != Some(true) => Ok(ShapeColour::Rgb(0xFF_FF_FF)),
                None if absent => Ok(ShapeColour::Rgb(0)),
                None if line && lines.is_none() => Ok(ShapeColour::Rgb(0)),
                None => {
                    let AutoValue::I4(bgr) = self.paint_color(target, call, paint)? else { return Err(geometry::type_mismatch()) };
                    let bgr = bgr as u32;
                    Ok(ShapeColour::Rgb((bgr & 0xFF) << 16 | bgr & 0xFF00 | bgr >> 16))
                }
            }
        };
        let bad = || AutoError::excel(-2147024809, "The specified value is out of range.");
        let share = || number(one(call)?).and_then(|by| if (-1.0..=1.0).contains(&by) { Ok(by) } else { Err(bad()) });
        match (class, member, kind) {
            (_, _, Get) => {
                no_args(call)?;
                Ok(match (class, member) {
                    ("LineFormat", "Visible") => {
                        // The points of a scatter chart have no line between them.
                        let bare = lines == Some(true) && held.none;
                        AutoValue::I4(if held.none && (!styled || bare) { 0 } else { -1 })
                    }
                    ("LineFormat", "Weight") if styled && absent => AutoValue::R4(UNSTATED),
                    ("LineFormat", "Weight") if styled && matches!(paint, Paint::Area | Paint::Plot) => {
                        let width = self.real_chart(target, |chart| {
                            let plain = crate::chart_styles::plain(chart);
                            if paint == Paint::Area { plain.area_paint.width } else { plain.plot_paint.width }
                        })?;
                        AutoValue::R4(width.map_or(UNSTATED, |width| (f64::from(width) / 12_700.) as f32))
                    }
                    ("LineFormat", "Weight" | "DashStyle") if matches!(paint, Paint::Point(..)) => {
                        let (width, dash) = self.point_line(target, paint)?;
                        match member {
                            "Weight" => AutoValue::R4(width.map_or(UNSTATED, |width| (f64::from(width) / 12_700.) as f32)),
                            _ => {
                                let dash = dash.as_deref().unwrap_or("solid");
                                AutoValue::I4(super::drawing_facts::DASHES.iter().find(|(_, name)| *name == dash).map_or(1, |(number, _)| *number))
                            }
                        }
                    }
                    ("LineFormat", _) if member != "Transparency" => return self.chart_line_get(target, call),
                    ("FillFormat", "Visible") => AutoValue::I4(if held.none && !styled { 0 } else { -1 }),
                    ("FillFormat", "Type") => AutoValue::I4(if styled { -2 } else if held.gradient { 3 } else { 1 }),
                    (_, "Transparency") if styled => AutoValue::R4(UNSTATED),
                    (_, "Transparency") => AutoValue::R4(transparency(&shown()?) as f32),
                    // A hidden color is still there, and one that was taken away is white (Excel 16.0.20729).
                    (_, "RGB") if held.none && lines != Some(true) && !line && !styled => match &held.color {
                        Some(token) => AutoValue::I4(self.chart_shows(target, token)?.unwrap_or(0)),
                        None => AutoValue::I4(0xFF_FF_FF),
                    },
                    (_, "RGB") if absent => AutoValue::I4(0),
                    (_, "RGB") => match &held.color {
                        Some(token) => AutoValue::I4(self.chart_shows(target, token)?.unwrap_or(0)),
                        None if line && !matches!(paint, Paint::Point(..)) => return self.chart_line_get(target, call),
                        None => return self.paint_color(target, call, paint),
                    },
                    (_, "ObjectThemeColor") => AutoValue::I4(match held.color.as_deref().map(colour_of) {
                        _ if absent => -2,
                        Some(colour) if !styled => match base(&colour) {
                            ShapeColour::Scheme(name) => THEME.iter().find(|(_, known)| known == name).map_or(0, |(number, _)| *number as i32),
                            _ => 0,
                        },
                        _ => 0,
                    }),
                    (_, "Type") => AutoValue::I4(match held.color.as_deref().map(colour_of) {
                        Some(colour) if !styled && matches!(base(&colour), ShapeColour::Scheme(_)) => 2,
                        _ if absent => -2,
                        _ => 1,
                    }),
                    (_, "Brightness") if !absent => AutoValue::R4(held.color.as_deref().map_or(0., |token| brightness(&colour_of(token))) as f32),
                    (_, "TintAndShade") if !absent && !styled => AutoValue::R4(held.color.as_deref().map_or(0., |token| tint(&colour_of(token))) as f32),
                    (_, "Brightness" | "TintAndShade") => AutoValue::R4(0.),
                    _ => return Err(AutoError::not_modelled(format!("{} of a chart", call.label()), OWNER)),
                })
            }
            ("LineFormat", "Weight" | "DashStyle", Put) => {
                let (mut width, mut dash) = self.point_line(target, paint)?;
                if member == "Weight" {
                    let points = number(one(call)?)?;
                    if !(0.0..=1584.0).contains(&points) {
                        return Err(bad());
                    }
                    width = Some((points * 12_700.).round() as u32);
                } else {
                    let asked = geometry::integer(one(call)?)?;
                    dash = Some(super::drawing_facts::DASHES.iter().find(|(number, _)| i64::from(*number) == asked).ok_or_else(bad)?.1.to_owned());
                }
                let color = match &held.color {
                    Some(token) => token.clone(),
                    None => token_of(&shown()?),
                };
                self.change_chart(target, call, |chart| {
                    put_face(chart, paint, true, Some(&color))?;
                    let Paint::Point(key, point) = paint else { return Err(geometry::type_mismatch()) };
                    if let Some((_, own)) = series_mut(chart, key)?.points.iter_mut().find(|(at, _)| *at == point) {
                        (own.width, own.dash) = (width, dash.clone());
                    }
                    Ok(())
                })
            }
            (_, "Solid", Method) => {
                no_args(call)?;
                if held.gradient { put(Some(&shown()?)) } else { Ok(AutoValue::Empty) }
            }
            (_, "Visible", Put) => match (geometry::integer(one(call)?)? != 0, held.none) {
                (true, true) => put(Some(&ShapeColour::Rgb(0xFF_FF_FF))),
                (true, false) => Ok(AutoValue::Empty),
                (false, _) => put(None),
            },
            (_, "RGB", Put) => {
                let asked = u32::try_from(geometry::integer(one(call)?)?).ok().filter(|color| *color <= 0xFF_FF_FF).ok_or_else(|| AutoError::excel(1004, format!("Unable to set the RGB property of the {class} class")))?;
                put(Some(&ShapeColour::Rgb((asked & 0xFF) << 16 | asked & 0xFF00 | asked >> 16)))
            }
            (_, "ObjectThemeColor", Put) => {
                let asked = geometry::integer(one(call)?)?;
                let name = THEME.iter().find(|(number, _)| *number == asked).ok_or_else(bad)?.1;
                put(Some(&ShapeColour::Scheme(name.to_owned())))
            }
            (_, "SchemeColor", Put) => {
                let at = u32::try_from(geometry::integer(one(call)?)?).ok().filter(|at| (8..64).contains(at)).ok_or_else(bad)?;
                let hex = self.read_host(target, |session, _, _| Ok(session.host().indexed_color(at)))?;
                let rgb = hex.and_then(|hex| u32::from_str_radix(&hex[hex.len().saturating_sub(6)..], 16).ok()).ok_or_else(bad)?;
                put(Some(&ShapeColour::Rgb(rgb)))
            }
            (_, "Brightness", Put) => put(Some(&with_brightness(&shown()?, share()?))),
            (_, "TintAndShade", Put) => put(Some(&with_tint(&shown()?, share()?))),
            (_, "Transparency", Put) => {
                let clear = share()?;
                if clear < 0. {
                    return Err(bad());
                }
                if held.none || held.gradient {
                    return Err(AutoError::not_modelled(format!("{} of a part of a chart without a plain color", call.label()), OWNER));
                }
                put(Some(&with_transparency(shown()?, clear)))
            }
            _ => Err(AutoError::not_modelled(format!("{} of a chart", call.label()), OWNER)),
        }
    }
}
