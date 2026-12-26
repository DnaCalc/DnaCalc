//! Shapes that a macro draws from points (dc-3zb90): `Shapes.AddPolyline`, `AddCurve`, and `BuildFreeform` with
//! `FreeformBuilder.AddNodes` and `ConvertToShape`. Compared with Excel 16.0.20729 on
//! 26 December 2026.
use super::report::report;
use super::report_draw::number;
use super::*;
use crate::{Points, ShapeChange, WorkbookCommand};
use InvokeKind::Method;
use calc_doc_model::{CustomGeometry, GeometryCommand, GeometryPath, GeometryPoint};
use calc_object_model::{ReportItem, ShapeLook};

const FREEFORMS: &str = "dc-3zb90";
const EMU: f64 = 12_700.0;

/// One piece of a freeform, its points on the sheet, in points.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Segment {
    Move((f64, f64)),
    Line((f64, f64)),
    Curve([(f64, f64); 3]),
    /// A curve whose handles Excel chooses once the whole shape is known ([`bent`]).
    Smooth((f64, f64)),
}

impl Segment {
    fn points(&self) -> &[(f64, f64)] {
        match self {
            Segment::Move(at) | Segment::Line(at) | Segment::Smooth(at) => std::slice::from_ref(at),
            Segment::Curve(points) => points,
        }
    }
}

/// The path with handles for its smooth curves. At a point between two curves the line runs along the way from the point
/// before to the point after, and each handle has a sixth of that way; at an end it runs to the next point. One curve
/// alone, the last of two, and curves along one line are straight. Excel gives the handle at the last point of a longer
/// open path a quarter more; why is not known.
fn bent(path: &[Segment]) -> Vec<Segment> {
    let mut made: Vec<Segment> = Vec::new();
    let mut rest = path;
    while let Some(first) = rest.first() {
        let run: Vec<(f64, f64)> = rest.iter().map_while(|segment| if let Segment::Smooth(at) = segment { Some(*at) } else { None }).collect();
        if run.is_empty() {
            made.push(first.clone());
            rest = &rest[1..];
            continue;
        }
        rest = &rest[run.len()..];
        let start = made.last().and_then(|segment| segment.points().last()).copied().unwrap_or(run[0]);
        let points: Vec<(f64, f64)> = std::iter::once(start).chain(run).collect();
        let end = points.len() - 1;
        let (across, down) = (points[end].0 - start.0, points[end].1 - start.1);
        let closed = end > 2 && across == 0.0 && down == 0.0;
        let straight = points.windows(3).all(|three| {
            let [a, b, c] = three else { return true };
            ((b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0)).abs() < 1e-9
        });
        let handle = |at: usize| {
            let (before, after) = match at {
                _ if closed && (at == 0 || at == end) => (points[end - 1], points[1]),
                0 => (points[0], points[1]),
                _ if at == end => (points[end - 1], points[end]),
                _ => (points[at - 1], points[at + 1]),
            };
            let part = if at == end && !closed { 5.0 / 24.0 } else { 1.0 / 6.0 };
            ((after.0 - before.0) * part, (after.1 - before.1) * part)
        };
        for at in 1..=end {
            let to = points[at];
            made.push(if straight || end == 2 && at == 2 {
                Segment::Line(to)
            } else {
                let (from, (dx, dy), (ex, ey)) = (points[at - 1], handle(at - 1), handle(at));
                Segment::Curve([(from.0 + dx, from.1 + dy), (to.0 - ex, to.1 - ey), to])
            });
        }
    }
    made
}

fn out_of_range() -> AutoError {
    AutoError::excel(-2147024809, "The specified value is out of range.")
}

/// The points of a `SafeArrayOfPoints`: a row for each, x before y.
fn points(value: &AutoValue) -> Result<Vec<(f64, f64)>, AutoError> {
    let AutoValue::Array(array) = value else { return Err(geometry::type_mismatch()) };
    let calc_object_model::AutoArrayShape::Matrix { columns: 2, .. } = array.shape else { return Err(out_of_range()) };
    array.values.chunks_exact(2).map(|pair| Ok((number(&pair[0])?, number(&pair[1])?))).collect()
}

impl WorkbookAutomation {
    pub(super) fn register_freeforms(handlers: &mut Handlers<Self>) {
        handlers.on("Shapes", "AddPolyline", Method, |m, t, c| {
            let [given] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let mut points = points(given)?.into_iter();
            let mut path = vec![Segment::Move(points.next().ok_or_else(out_of_range)?)];
            path.extend(points.map(Segment::Line));
            let open = path.first().map(Segment::points) != path.last().map(Segment::points);
            let made = m.add_freeform(t, c, &path)?;
            // A line that does not come back to its start holds no colour.
            if open && let AutoValue::Object(shape) = &made {
                let id = Self::shape_id_of(shape)?;
                m.shape_command(shape, c, ShapeChange::Fill { id, fill: calc_doc_model::ShapeFill::None })?;
            }
            Ok(made)
        });
        handlers.on("Shapes", "AddCurve", Method, |m, t, c| {
            let [given] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let points = points(given)?;
            // The first point, then three for each curve.
            if points.len() < 4 || points.len() % 3 != 1 {
                return Err(AutoError::excel(1004, "The specified input array contains an invalid number of points."));
            }
            let mut path = vec![Segment::Move(points[0])];
            path.extend(points[1..].chunks_exact(3).map(|three| Segment::Curve([three[0], three[1], three[2]])));
            m.add_freeform(t, c, &path)
        });
        handlers.on("Shape", "Nodes", InvokeKind::Get, |m, t, c| {
            no_args(c)?;
            let (workbook, sheet, _) = Self::report_key(t)?;
            let id = Self::shape_only(t)?;
            m.read_host(t, |session, sheet, _| Self::shape_of(session, sheet, id).map(|_| ()))?;
            Ok(report(workbook, sheet, "ShapeNodes", ReportItem::ShapeLook(id, ShapeLook::Nodes)))
        });
        handlers.on("ShapeNodes", "Count", InvokeKind::Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.nodes_of(t)?.len() as i32))
        });
        handlers.on("ShapeNodes", "Item", Method, |m, t, c| {
            let [index] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let index = geometry::integer(index)?;
            let count = m.nodes_of(t)?.len() as i64;
            let (workbook, sheet, item) = Self::report_key(t)?;
            let ReportItem::ShapeLook(id, _) = item else { return Err(geometry::type_mismatch()) };
            if !(1..=count).contains(&index) {
                return Err(AutoError::excel(-2147024809, "The index into the specified collection is out of bounds."));
            }
            Ok(report(workbook, sheet, "ShapeNode", ReportItem::ShapeLook(id, ShapeLook::Node(index as u32))))
        });
        for member in ["Points", "SegmentType", "EditingType"] {
            handlers.on("ShapeNode", member, InvokeKind::Get, |m, t, c| {
                no_args(c)?;
                let ReportItem::ShapeLook(_, ShapeLook::Node(at)) = Self::report_key(t)?.2 else { return Err(geometry::type_mismatch()) };
                let nodes = m.nodes_of(t)?;
                let ((x, y), curve, first) = *nodes.get(at as usize - 1).ok_or_else(out_of_range)?;
                Ok(match c.member.name.as_str() {
                    "SegmentType" => AutoValue::I4(i32::from(curve)),
                    "EditingType" => AutoValue::I4(i32::from(!first)),
                    _ => AutoValue::Array(Box::new(calc_object_model::AutoArray {
                        shape: calc_object_model::AutoArrayShape::Matrix { rows: 1, columns: 2, lower: (1, 1) },
                        values: vec![AutoValue::R4(x as f32), AutoValue::R4(y as f32)].into(),
                    })),
                })
            });
        }
        handlers.on("Shapes", "BuildFreeform", Method, |m, t, c| {
            let [_, x, y] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let start = Segment::Move((number(x)?, number(y)?));
            let (workbook, sheet, item) = Self::report_key(t)?;
            m.read_host(t, |_, _, _| Ok(()))?;
            let runtime = m.runtime();
            let mut held = runtime.app.freeforms.borrow_mut();
            held.push(vec![start]);
            Ok(report(workbook, sheet, "FreeformBuilder", ReportItem::Freeform(held.len() as u32 - 1, Box::new(item))))
        });
        handlers.on("FreeformBuilder", "AddNodes", Method, |m, t, c| {
            if !(4..=8).contains(&c.args.len()) {
                return Err(geometry::bad_count());
            }
            let point = |at: usize| Ok::<_, AutoError>((number(c.arg(at))?, number(c.arg(at + 1))?));
            let (curved, corner) = (geometry::integer(c.arg(0))? != 0, geometry::integer(c.arg(1))? != 0);
            let segment = match (curved, corner) {
                (false, _) => Segment::Line(point(2)?),
                (true, true) if c.args.len() == 8 => Segment::Curve([point(2)?, point(4)?, point(6)?]),
                (true, true) => return Err(out_of_range()),
                (true, false) => Segment::Smooth(point(2)?),
            };
            m.runtime().app.freeforms.borrow_mut().get_mut(Self::freeform_of(t)?.0).ok_or_else(busy)?.push(segment);
            Ok(AutoValue::Empty)
        });
        handlers.on("FreeformBuilder", "ConvertToShape", Method, |m, t, c| {
            no_args(c)?;
            let (at, drawing) = Self::freeform_of(t)?;
            let path = m.runtime().app.freeforms.borrow().get(at).cloned().ok_or_else(busy)?;
            let (workbook, sheet, _) = Self::report_key(t)?;
            let AutoValue::Object(shapes) = report(workbook, sheet, "Shapes", drawing) else { return Err(busy()) };
            m.add_freeform(&shapes, c, &path)
        });
    }

    /// The points of a drawn shape, as `ShapeNodes` counts them: the place of each in points, whether it is of a curve, and
    /// whether it begins the path. The point that closes a path is the first one, not another.
    fn nodes_of(&self, target: &ObjectRef) -> Result<Vec<((f64, f64), bool, bool)>, AutoError> {
        let (_, _, item) = Self::report_key(target)?;
        let ReportItem::ShapeLook(id, _) = item else { return Err(geometry::type_mismatch()) };
        let (workbook, sheet, _) = Self::report_key(target)?;
        let AutoValue::Object(shape) = report(workbook, sheet, "Shape", ReportItem::Shape(id)) else { return Err(busy()) };
        let side = |name: &str| self.invoke_named(&shape, name, InvokeKind::Get, &[]).and_then(|value| number(&value));
        let place = [side("Left")?, side("Top")?, side("Width")?, side("Height")?];
        let paths = self.read_host(target, |session, sheet, _| {
            Ok(Self::shape_of(session, sheet, id)?.custom_geometry.map(|geometry| geometry.paths).unwrap_or_default())
        })?;
        let mut nodes = Vec::new();
        for path in &paths {
            let across = path.width.filter(|width| *width > 0).map_or(1.0 / EMU, |width| place[2] / width as f64);
            let down = path.height.filter(|height| *height > 0).map_or(1.0 / EMU, |height| place[3] / height as f64);
            let at = |(x, y): &GeometryPoint| -> Result<(f64, f64), AutoError> {
                let read = |text: &str| text.parse::<f64>().map_err(|_| AutoError::not_modelled("Shape.Nodes of a shape with formulas for its points", FREEFORMS));
                Ok((place[0] + read(x)? * across, place[1] + read(y)? * down))
            };
            let first = nodes.len();
            for command in &path.commands {
                match command {
                    GeometryCommand::Move(to) => nodes.push((at(to)?, false, true)),
                    GeometryCommand::Line(to) => nodes.push((at(to)?, false, false)),
                    GeometryCommand::Cubic(points) => {
                        for point in points {
                            nodes.push((at(point)?, true, false));
                        }
                    }
                    GeometryCommand::Close => {
                        let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6;
                        if nodes.len() > first + 1 && near(nodes[first].0, nodes[nodes.len() - 1].0) {
                            nodes.pop();
                        }
                    }
                    _ => return Err(AutoError::not_modelled("Shape.Nodes of a shape with arcs", FREEFORMS)),
                }
            }
        }
        if nodes.is_empty() {
            return Err(AutoError::excel(1004, "This member can only be accessed for a freeform object."));
        }
        Ok(nodes)
    }

    fn freeform_of(target: &ObjectRef) -> Result<(usize, ReportItem), AutoError> {
        match Self::report_key(target)?.2 {
            ReportItem::Freeform(at, drawing) => Ok((at as usize, *drawing)),
            _ => Err(geometry::type_mismatch()),
        }
    }

    /// Puts the path on the drawing `target`: its rectangle is the one its points fill, and it is closed when it ends
    /// where it began.
    fn add_freeform(&self, target: &ObjectRef, call: &Call<'_>, path: &[Segment]) -> Reply {
        let path = &bent(path);
        let all: Vec<(f64, f64)> = path.iter().flat_map(|segment| segment.points().iter().copied()).collect();
        if all.len() < 2 || all.iter().any(|(x, y)| !x.is_finite() || !y.is_finite() || *x < 0.0 || *y < 0.0) {
            return Err(out_of_range());
        }
        let least = |side: fn(&(f64, f64)) -> f64| all.iter().map(side).fold(f64::INFINITY, f64::min);
        let most = |side: fn(&(f64, f64)) -> f64| all.iter().map(side).fold(f64::NEG_INFINITY, f64::max);
        let (left, top) = (least(|at| at.0), least(|at| at.1));
        let (width, height) = (most(|at| at.0) - left, most(|at| at.1) - top);
        let emu = |points: f64| (points * EMU).round() as i64;
        let point = |(x, y): (f64, f64)| -> GeometryPoint { (emu(x - left).to_string(), emu(y - top).to_string()) };
        let mut commands: Vec<GeometryCommand> = path.iter().map(|segment| match segment {
            Segment::Move(at) => GeometryCommand::Move(point(*at)),
            Segment::Line(at) | Segment::Smooth(at) => GeometryCommand::Line(point(*at)),
            Segment::Curve(points) => GeometryCommand::Cubic(points.map(point)),
        }).collect();
        if all.first() == all.last() {
            commands.push(GeometryCommand::Close);
        }
        let geometry = CustomGeometry {
            text_rect: Some(["l", "t", "r", "b"].map(str::to_owned)),
            paths: vec![GeometryPath { width: Some(emu(width)), height: Some(emu(height)), fill: None, stroke: true, commands }],
            ..Default::default()
        };
        let (workbook, sheet, _) = Self::report_key(target)?;
        let mut id = None;
        self.command(call, |session| {
            self.guard_drawing_objects(session, sheet)?;
            let (own, next) = Self::next_shape(session, target)?;
            id = Some(own);
            Ok(WorkbookCommand::Shape {
                sheet,
                revision: session.host().revision().get(),
                change: Self::on_drawing(target, ShapeChange::AddFreeform {
                    geometry: Box::new(geometry.clone()),
                    left: Points::new(left),
                    top: Points::new(top),
                    width: Points::new(width),
                    height: Points::new(height),
                    name: format!("Freeform {}", next - 1),
                }),
            })
        })?;
        Ok(report(workbook, sheet, "Shape", ReportItem::Shape(id.ok_or_else(busy)?)))
    }
}
