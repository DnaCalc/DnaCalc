//! `Range.Borders`, `Border` and `Range.BorderAround`, written through Format Cells' Border tab one edge at a time.
use super::interior::{color_bgr, color_index};
use super::mutation::PreWrite;
use super::*;
use crate::format_edges::{span, strips as side_strips};
use crate::{EdgeChange, EdgeLine, EdgeWeight, EdgesPatch, FillColor, decompose_edge};
use calc_doc_model::{Border, BorderEdge};
use calc_session_types::BorderSide;

const AUTOMATIC_COLOR: i32 = -4105;
const NO_LINE: i32 = -4142;
// XlBordersIndex.
pub(super) const DIAGONAL_DOWN: i32 = 5;
pub(super) const DIAGONAL_UP: i32 = 6;
pub(in crate::automation) const LEFT: i32 = 7;
pub(in crate::automation) const TOP: i32 = 8;
pub(in crate::automation) const BOTTOM: i32 = 9;
pub(in crate::automation) const RIGHT: i32 = 10;
pub(super) const INSIDE_VERTICAL: i32 = 11;
pub(super) const INSIDE_HORIZONTAL: i32 = 12;
const OUTSIDE_SIDES: &[(i32, BorderSide)] = &[
    (LEFT, BorderSide::Left),
    (TOP, BorderSide::Top),
    (BOTTOM, BorderSide::Bottom),
    (RIGHT, BorderSide::Right),
];
pub(super) const LINES: &[(i32, EdgeLine)] = &[
    (NO_LINE, EdgeLine::None),
    (1, EdgeLine::Continuous),
    (-4115, EdgeLine::Dash),
    (4, EdgeLine::DashDot),
    (5, EdgeLine::DashDotDot),
    (-4118, EdgeLine::Dot),
    (-4119, EdgeLine::Double),
    (13, EdgeLine::SlantDashDot),
];
pub(super) const WEIGHTS: &[(i32, EdgeWeight)] = &[
    (1, EdgeWeight::Hairline),
    (2, EdgeWeight::Thin),
    (-4138, EdgeWeight::Medium),
    (4, EdgeWeight::Thick),
];

/// One edge of an area: the cells carrying it and which side of their format changes.
struct Strip {
    area: GridArea,
    edge: i32,
    primary: bool,
}

/// The strips Excel changes for one border index of one area, including the neighbours' matching edges.
fn strips(area: GridArea, edge: i32) -> Result<Vec<Strip>, AutoError> {
    let (r1, c1, r2, c2) = (
        area.first().row(),
        area.first().column(),
        area.last().row(),
        area.last().column(),
    );
    let mut out = Vec::new();
    let mut add = |area, edge, primary| {
        out.push(Strip {
            area,
            edge,
            primary,
        })
    };
    if let Some((_, side)) = OUTSIDE_SIDES.iter().find(|(index, _)| *index == edge) {
        let (primary, neighbour) = side_strips(area, *side);
        add(primary, edge, true);
        if let Some((neighbour, side)) = neighbour {
            let (index, _) = OUTSIDE_SIDES
                .iter()
                .find(|(_, mapped)| *mapped == side)
                .expect("each outside side has an Excel index");
            add(neighbour, *index, false);
        }
        return Ok(out);
    }
    match edge {
        INSIDE_VERTICAL => {
            if c1 == c2 {
                return Err(format_error());
            }
            add(span(area, (r1, r2), (c1, c2 - 1)), RIGHT, true);
            add(span(area, (r1, r2), (c1 + 1, c2)), LEFT, true);
        }
        INSIDE_HORIZONTAL => {
            if r1 == r2 {
                return Err(format_error());
            }
            add(span(area, (r1, r2 - 1), (c1, c2)), BOTTOM, true);
            add(span(area, (r1 + 1, r2), (c1, c2)), TOP, true);
        }
        DIAGONAL_DOWN | DIAGONAL_UP => add(area, edge, true),
        _ => return Err(format_error()),
    }
    Ok(out)
}

/// The edges that an index of `Borders` stands for. `xlLeft` to `xlBottom` and 1 to 4, from before `xlEdgeLeft`, are that
/// side of every cell (Excel 16.0.20729).
fn edge_list(edge: i32) -> Vec<i32> {
    match edge {
        0 => vec![LEFT, TOP, BOTTOM, RIGHT, INSIDE_VERTICAL, INSIDE_HORIZONTAL],
        1 | -4131 => vec![LEFT, INSIDE_VERTICAL],
        2 | -4152 => vec![RIGHT, INSIDE_VERTICAL],
        3 | -4160 => vec![TOP, INSIDE_HORIZONTAL],
        4 | -4107 => vec![BOTTOM, INSIDE_HORIZONTAL],
        edge => vec![edge],
    }
}

/// What a value given to a member of `Border` or `Borders` changes.
fn border_change(call: &Call<'_>) -> Result<EdgeChange, AutoError> {
    format_arity(call, 1)?;
    let mut change = EdgeChange::default();
    match call.member.name.as_str() {
        // The line styles of Excel 4 count too, those from 8 on by their pattern alone (Excel 16.0.20729).
        "LineStyle" => {
            const OLD: &[(i32, i32)] = &[(0, NO_LINE), (2, -4115), (3, -4118), (6, 13), (7, 1), (8, -4115), (9, -4119), (12, -4119)];
            change.line = Some(pick(LINES, super::listed_format_arg(OLD, call)?).map_err(|_| unable_to_set("LineStyle"))?);
        }
        "Weight" => change.weight = Some(pick(WEIGHTS, super::listed_format_arg(&[(3, -4138)], call)?)?),
        // -1 leaves the line as it is; an index of none or -1 gives a line the automatic color and draws none (Excel 16.0.20729).
        "Color" => change.color = Some(super::color_arg(call)?).filter(|rgb| *rgb != -1).map(rgb_color),
        "ThemeColor" => change.color = Some(FillColor::Theme(super::theme_color_arg(call)?)),
        "TintAndShade" => change.tint = Some(super::tint_arg(call)?),
        _ => {
            let index = integral_format_arg(call)?;
            change.drawn_only = matches!(index, NO_LINE | -1);
            change.color = Some(if change.drawn_only { FillColor::Automatic } else { indexed_color(index)? });
        }
    }
    Ok(change)
}

fn set_edge(edges: &mut EdgesPatch, edge: i32, change: &EdgeChange) {
    let slot = match edge {
        LEFT => &mut edges.left,
        RIGHT => &mut edges.right,
        TOP => &mut edges.top,
        BOTTOM => &mut edges.bottom,
        DIAGONAL_UP => &mut edges.diagonal_up,
        _ => &mut edges.diagonal_down,
    };
    *slot = Some(change.clone());
}

fn patch_for(edge: i32, change: &EdgeChange) -> FormatPatch {
    let mut edges = EdgesPatch::default();
    set_edge(&mut edges, edge, change);
    FormatPatch {
        edges: Some(edges),
        ..Default::default()
    }
}

pub(in crate::automation) fn cell_border(host: &HostState, style: u32) -> Result<Option<&Border>, AutoError> {
    crate::border_for_style(host.styles(), style)
        .map_err(|reason| AutoError::not_modelled(reason, OWNER))
}

pub(in crate::automation) fn side(border: Option<&Border>, edge: i32) -> Option<&BorderEdge> {
    let border = border?;
    match edge {
        LEFT => border.left.as_ref(),
        RIGHT => border.right.as_ref(),
        TOP => border.top.as_ref(),
        BOTTOM => border.bottom.as_ref(),
        INSIDE_VERTICAL => border.vertical.as_ref(),
        INSIDE_HORIZONTAL => border.horizontal.as_ref(),
        DIAGONAL_UP => border.diagonal.as_ref().filter(|_| border.diagonal_up),
        _ => border.diagonal.as_ref().filter(|_| border.diagonal_down),
    }
}

/// An edge that a style does not have.
const NO_EDGE: i32 = -1;

impl WorkbookAutomation {
    pub(super) fn register_range_borders(handlers: &mut Handlers<Self>) {
        handlers.on("Range", "Borders", InvokeKind::Get, Self::range_borders);
        handlers.on("Borders", "Item", InvokeKind::Get, Self::borders_item);
        handlers.on("Borders", "_Default", InvokeKind::Get, Self::borders_item);
        for interface in ["Borders", "Border"] {
            for member in ["LineStyle", "Weight", "Color", "ColorIndex", "ThemeColor", "TintAndShade"] {
                handlers.on(
                    interface,
                    member,
                    InvokeKind::Get,
                    Self::get_border_property,
                );
                handlers.on(
                    interface,
                    member,
                    InvokeKind::Put,
                    Self::put_border_property,
                );
            }
        }
        // An older name for the kind of line.
        for kind in [InvokeKind::Get, InvokeKind::Put] {
            handlers.on("Borders", "Value", kind, |m, t, c| m.invoke_named(t, "LineStyle", c.member.invoke, &c.args));
        }
        // ww23: Borders.Count is 6 for a cell and for a range alike.
        handlers.on("Borders", "Count", InvokeKind::Get, Self::borders_count);
        handlers.on(
            "Range",
            "BorderAround",
            InvokeKind::Method,
            Self::border_around,
        );
    }

    /// The border of a style that `Style.Borders(Index)` names: as recorded macros do by `xlLeft` and its like, or as
    /// `Range.Borders` does.
    pub(super) fn style_edge(index: i32) -> Result<i32, AutoError> {
        Ok(match index {
            1 | -4131 => LEFT,
            2 | -4152 => RIGHT,
            3 | -4160 => TOP,
            4 | -4107 => BOTTOM,
            DIAGONAL_DOWN | DIAGONAL_UP => index,
            // Excel takes the numbers of a range's edges and does nothing with them (Excel 16.0.20729).
            LEFT..=INSIDE_HORIZONTAL => NO_EDGE,
            _ => return Err(format_error()),
        })
    }

    fn style_edges(edge: i32) -> impl Iterator<Item = i32> {
        [LEFT, RIGHT, TOP, BOTTOM, DIAGONAL_DOWN, DIAGONAL_UP].into_iter().filter(move |one| edge == 0 || *one == edge)
    }

    fn style_border_get(&self, call: &Call<'_>, index: u32, edge: i32) -> Reply {
        format_arity(call, 0)?;
        let member = call.member.name.as_str();
        if edge == NO_EDGE {
            return Ok(AutoValue::I4(if member == "Weight" { 2 } else { -4142 }));
        }
        self.with_write(|session| {
            let host = session.host();
            let styles = host.styles();
            let xf = styles.cell_styles[self.resolve_style_pos(styles, index)?].xf_id;
            let border = styles.cell_style_formats.get(xf as usize).and_then(|xf| styles.borders.get(xf.border_id.unwrap_or(0) as usize));
            let mut held = None;
            for edge in Self::style_edges(edge) {
                let side = side(border, edge);
                let value = if member == "TintAndShade" {
                    super::read_style_tint(side.and_then(|side| side.color.as_ref()))?
                } else {
                    f64::from(edge_property(host, side, member)?)
                };
                if held.is_some_and(|held| held != value) {
                    return Ok(AutoValue::Null);
                }
                held = Some(value);
            }
            held.map(|value| if member == "TintAndShade" { AutoValue::R8(value) } else { super::color_number(member, value as i32) }).ok_or_else(format_error)
        })
    }

    fn style_border_put(&self, call: &Call<'_>, index: u32, edge: i32) -> Reply {
        let change = border_change(call)?;
        if edge == NO_EDGE {
            return Ok(AutoValue::Empty);
        }
        let mut edges = EdgesPatch::default();
        for edge in Self::style_edges(edge) {
            set_edge(&mut edges, edge, &change);
        }
        self.change_style(call, index, |index| crate::StyleChange::Border { index, edges: Box::new(edges.clone()) })
    }

    fn range_borders(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 0)?;
        self.edge_object(target, "Borders", 0)
    }

    fn borders_count(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        format_arity(call, 0)?;
        let _ = target;
        Ok(AutoValue::I4(6))
    }

    fn borders_item(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if super::conditions::is_condition_part(target) {
            return self.condition_borders_item(target, call);
        }
        format_arity(call, 1)?;
        let edge = integral_format_arg(call)?;
        if let ObjectKey::StyleEdge { workbook, index, .. } = target.key {
            return Ok(AutoValue::Object(object("Border", ObjectKey::StyleEdge { workbook, index, edge: Self::style_edge(edge)? })));
        }
        if !matches!(edge, 1..=INSIDE_HORIZONTAL | -4131 | -4152 | -4160 | -4107) {
            return Err(format_error());
        }
        self.edge_object(target, "Border", edge)
    }

    fn edge_object(&self, target: &ObjectRef, class: &'static str, edge: i32) -> Reply {
        let (ObjectKey::RangeEdge { .. } | ObjectKey::Range(_) | ObjectKey::RangeView { .. } | ObjectKey::RangeFormat(_)) =
            target.key
        else {
            return Err(geometry::type_mismatch());
        };
        self.with_range(target, |access, _, range, _| {
            let reference = self.retain_range(access, range)?;
            Ok(AutoValue::Object(object(
                class,
                ObjectKey::RangeEdge { reference, edge },
            )))
        })
    }

    fn get_border_property(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if super::conditions::is_condition_part(target) {
            return self.condition_border_get(target, call);
        }
        if matches!(
            target.key,
            ObjectKey::Report {
                item: calc_object_model::ReportItem::ChartBorder(..)
                    | calc_object_model::ReportItem::SeriesBorder(..)
                    | calc_object_model::ReportItem::ChartPaint(_, calc_object_model::Paint::Point(..), _),
                ..
            }
        ) {
            return self.chart_border_get(target, call);
        }
        if let ObjectKey::StyleEdge { index, edge, .. } = target.key {
            return self.style_border_get(call, index, edge);
        }
        format_arity(call, 0)?;
        let ObjectKey::RangeEdge { edge: index, .. } = target.key else {
            return Err(geometry::type_mismatch());
        };
        let member = call.member.name.as_str();
        self.with_range(target, |access, _, range, _| {
            let Access::Session(session, _) = access else {
                return Err(AutoError::not_modelled(
                    format!("{} inside a worksheet invocation", call.label()),
                    OWNER,
                ));
            };
            let host = session.host();
            let mut uniform: Option<f64> = None;
            for edge in edge_list(index) {
                for area in range.areas() {
                    let strips = match strips(*area, edge) {
                        Ok(strips) => strips,
                        // One row has no line between rows; asked for alone, it reads as no line.
                        Err(_) => continue,
                    };
                    for strip in strips.iter().filter(|s| s.primary) {
                        let samples = format_samples(host, &[strip.area])
                            .map_err(|r| AutoError::not_modelled(r, OWNER))?;
                        for at in samples {
                            let border = cell_border(host, host.cell_style(at))?;
                            let side = side(border, strip.edge);
                            let value = if member == "TintAndShade" {
                                super::read_style_tint(side.and_then(|side| side.color.as_ref()))?
                            } else {
                                f64::from(edge_property(host, side, member)?)
                            };
                            if uniform.is_some_and(|prior| prior != value) {
                                return Ok(AutoValue::Null);
                            }
                            uniform = Some(value);
                        }
                    }
                }
            }
            let value = match uniform {
                Some(value) => value,
                None if member == "TintAndShade" => super::read_style_tint(None)?,
                None => f64::from(edge_property(host, None, member)?),
            };
            Ok(if member == "TintAndShade" { AutoValue::R8(value) } else { super::color_number(member, value as i32) })
        })
    }

    fn put_border_property(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if super::conditions::is_condition_part(target) {
            return self.condition_border_put(target, call);
        }
        if matches!(
            target.key,
            ObjectKey::Report {
                item: calc_object_model::ReportItem::ChartBorder(..)
                    | calc_object_model::ReportItem::SeriesBorder(..)
                    | calc_object_model::ReportItem::ChartPaint(_, calc_object_model::Paint::Point(..), _),
                ..
            }
        ) {
            return self.chart_border_put(target, call);
        }
        if let ObjectKey::StyleEdge { index, edge, .. } = target.key {
            return self.style_border_put(call, index, edge);
        }
        let ObjectKey::RangeEdge { edge: index, .. } = target.key else {
            return Err(geometry::type_mismatch());
        };
        let mut change = border_change(call)?;
        if index == 0 && change.drawn_only {
            // All borders of a range together lose their lines by an index of none or -1; one of them keeps its line
            // (Excel 16.0.20729).
            change = EdgeChange { line: Some(EdgeLine::None), ..EdgeChange::default() };
        }
        if change == EdgeChange::default() {
            // It draws no line where there is none (Excel 16.0.20729).
            return Ok(AutoValue::Empty);
        }
        self.write_edges(target, call, move |area| {
            let mut out = Vec::new();
            for edge in edge_list(index) {
                match strips(area, edge) {
                    Ok(list) => out.extend(
                        list.into_iter()
                              .map(|s| (vec![s.area], patch_for(s.edge, &change))),
                    ),
                    // A line between the rows of one row does nothing (Excel's answers).
                    Err(_) => {}
                }
            }
            Ok(out)
        })
    }

    fn border_around(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 5 {
            return Err(geometry::bad_count());
        }
        let given = |i: usize| !matches!(call.arg(i), AutoValue::Missing | AutoValue::Empty);
        let number = |i: usize| -> Result<i32, AutoError> {
            let value =
                super::super::report_draw::number(call.arg(i)).map_err(|_| format_error())?;
            if value.fract() != 0.0 || !value.is_finite() || value.abs() > f64::from(i32::MAX) {
                return Err(format_error());
            }
            Ok(value as i32)
        };
        if given(4) {
            return Err(AutoError::not_modelled(
                "Range.BorderAround ThemeColor",
                OWNER,
            ));
        }
        let line = if given(0) {
            pick(LINES, number(0)?)?
        } else {
            EdgeLine::Continuous
        };
        let weight = if given(1) {
            pick(WEIGHTS, number(1)?)?
        } else {
            EdgeWeight::Thin
        };
        let color = if given(3) {
            rgb_color(number(3)?)
        } else if given(2) {
            indexed_color(number(2)?)?
        } else {
            FillColor::Automatic
        };
        let change = EdgeChange {
            line: Some(line),
            weight: (line != EdgeLine::None).then_some(weight),
            color: (line != EdgeLine::None).then_some(color),
            tint: None,
            drawn_only: false,
        };
        self.write_edges(target, call, move |area| {
            let mut out = Vec::new();
            for edge in [LEFT, TOP, BOTTOM, RIGHT] {
                out.extend(
                    strips(area, edge)?
                        .into_iter()
                          .map(|s| (vec![s.area], patch_for(s.edge, &change))),
                );
            }
            Ok(out)
        })
    }

    pub(super) fn write_edges(
        &self,
        target: &ObjectRef,
        call: &Call<'_>,
        plan: impl Fn(GridArea) -> Result<Vec<(Vec<GridArea>, FormatPatch)>, AutoError>,
    ) -> Reply {
        let neither =
            |_: &HostSession, _: Option<ReferenceLike>| -> Result<SessionCommand, AutoError> {
                Err(AutoError::not_modelled(
                    format!("{} without a range", call.label()),
                    OWNER,
                ))
            };
        self.mutate_pre(
            target,
            call,
            OWNER,
            |session, reference| {
                let range = reference.ok_or_else(geometry::type_mismatch)?;
                for area in range.areas() {
                    self.guard_edit_as(session, area.sheet(), crate::ProtectedEdit::Format, || {
                        super::super::protection::property_refusal(call)
                    })?;
                }
                let mut stages = Vec::new();
                for area in range.areas() {
                    stages.extend(plan(*area)?);
                }
                for (areas, patch) in stages {
                    patch.validate().map_err(|_| format_error())?;
                    let receipt = session.execute(SessionCommand::Command(WorkbookCommand::FormatCells {
                            areas,
                            patch,
                        }),
                    );
                    if let Some(error) = receipt.error {
                        return Err(AutoError::not_modelled(
                            format!("{}: {error}", call.label()),
                            OWNER,
                        ));
                    }
                }
                Ok(PreWrite::Done)
            },
            neither,
        )
    }
}

fn unable_to_set(member: &str) -> AutoError {
    AutoError::excel(1004, format!("Unable to set the {member} property of the Border class"))
}

pub(super) fn pick<T: Copy>(table: &[(i32, T)], value: i32) -> Result<T, AutoError> {
    table
        .iter()
        .find(|(v, _)| *v == value)
        .map(|(_, t)| *t)
        .ok_or_else(format_error)
}

/// Excel takes "16777216" and answers 0: it keeps the three lowest bytes of the color, also below 0 (16.0.20729).
pub(super) fn rgb_color(rgb: i32) -> FillColor {
    let rgb = rgb as u32;
    FillColor::Rgb(format!(
        "{:06X}",
        (rgb & 0xFF) << 16 | rgb & 0xFF00 | rgb >> 16 & 0xFF
    ))
}

pub(super) fn indexed_color(index: i32) -> Result<FillColor, AutoError> {
    match index {
        // The macro recorder writes ColorIndex = 0 for an automatic line (Excel 16.0.20729, dc-jiaqa).
        AUTOMATIC_COLOR | NO_LINE | 0 => Ok(FillColor::Automatic),
        1..=56 => Ok(FillColor::Indexed(index as u8 + 7)),
        -1 => Err(AutoError::not_modelled("ColorIndex = -1 of a border", OWNER)),
        _ => Err(super::index_error()),
    }
}

pub(super) fn edge_property(
    host: &HostState,
    edge: Option<&BorderEdge>,
    member: &str,
) -> Result<i32, AutoError> {
    let style = edge.and_then(|e| e.style.as_deref());
    let (line, weight) = decompose_edge(style).ok_or_else(|| {
        AutoError::not_modelled(
            format!("Border style stored as {}", style.unwrap_or("")),
            OWNER,
        )
    })?;
    let color = edge.and_then(|e| e.color.as_ref());
    match member {
        "LineStyle" => Ok(LINES
            .iter()
            .find(|(_, l)| *l == line)
            .map(|(v, _)| *v)
            .expect("every line has a code")),
        // A border without a line reports thin, the weight a new line gets.
        "Weight" => Ok(WEIGHTS
            .iter()
            .find(|(_, w)| Some(*w) == weight.or(Some(EdgeWeight::Thin)))
            .map(|(v, _)| *v)
            .expect("every weight has a code")),
        "Color" => color_bgr(host, color, 0),
        "ThemeColor" => super::read_theme_color(color)
            .ok_or_else(|| AutoError::not_modelled("Border.ThemeColor without a theme colour", OWNER)),
        // ww23 (Excel 16.0.20625): an edge without a line reads ColorIndex xlNone, not automatic.
        _ if line == EdgeLine::None => Ok(NO_LINE),
        _ => color_index(host, color),
    }
}
