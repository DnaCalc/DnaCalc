//! Shapes that a macro draws from points (dc-3zb90): `Shapes.AddPolyline`, `AddCurve`, and `BuildFreeform` with
//! `FreeformBuilder.AddNodes` and `ConvertToShape`; changing the points, and the ends of connectors. Compared with Excel 16.0.20729 on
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

    fn points_mut(&mut self) -> &mut [(f64, f64)] {
        match self {
            Segment::Move(at) | Segment::Line(at) | Segment::Smooth(at) => std::slice::from_mut(at),
            Segment::Curve(points) => points,
        }
    }
}

/// The place of a node, counted from 0, for `member` of ShapeNodes.
fn node_at(member: &str, index: i64, nodes: &[((f64, f64), bool, bool)]) -> Result<usize, AutoError> {
    let found = usize::try_from(index - 1).ok().filter(|at| *at < nodes.len());
    found.ok_or_else(|| AutoError::excel(-2147467259, format!("Method '{member}' of object 'ShapeNodes' failed")))
}

fn only_connectors() -> AutoError {
    AutoError::excel(-2147024809, "This member can only be accessed for a connector.")
}

/// Where a curve from `start` over two handles to its end is least and most along one side.
fn reach(start: f64, [one, other, end]: [f64; 3]) -> (f64, f64) {
    let at = |t: f64| {
        let u = 1.0 - t;
        u * u * u * start + 3.0 * u * u * t * one + 3.0 * u * t * t * other + t * t * t * end
    };
    // The places where the slope is none: a t² + b t + c = 0.
    let (a, b, c) = (end - 3.0 * other + 3.0 * one - start, 2.0 * (other - 2.0 * one + start), one - start);
    let turns = if a.abs() < 1e-9 {
        [-c / b, f64::NAN]
    } else {
        let root = (b * b - 4.0 * a * c).sqrt();
        [(-b + root) / (2.0 * a), (-b - root) / (2.0 * a)]
    };
    turns.into_iter().filter(|t| (0.0..=1.0).contains(t)).map(at)
        .fold((start.min(end), start.max(end)), |(least, most), value| (least.min(value), most.max(value)))
}

/// The piece of the path that holds the point counted `at` from 0, and the place of the point in it.
fn piece_of(path: &[Segment], mut at: usize) -> Option<(usize, usize)> {
    for (piece, segment) in path.iter().enumerate() {
        let count = segment.points().len();
        if at < count {
            return Some((piece, at));
        }
        at -= count;
    }
    None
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

/// The geometry that draws `path`, and the rectangle its points fill: left, top, width and height in points. It is closed
/// when it ends where it began. The handles of curves count for the rectangle of a new shape; once its points were changed,
/// the shape reaches as far as its curves (Excel 16.0.20729).
fn drawn(path: &[Segment], handles: bool) -> Result<(CustomGeometry, [f64; 4]), AutoError> {
    let all: Vec<(f64, f64)> = path.iter().flat_map(|segment| segment.points().iter().copied()).collect();
    if all.len() < 2 || all.iter().any(|(x, y)| !x.is_finite() || !y.is_finite() || *x < 0.0 || *y < 0.0) {
        return Err(out_of_range());
    }
    let mut from = all[0];
    let mut reached: [(f64, f64); 2] = [(from.0, from.0), (from.1, from.1)];
    for segment in path {
        let points = segment.points();
        let sides: [fn(&(f64, f64)) -> f64; 2] = [|at| at.0, |at| at.1];
        for (held, side) in reached.iter_mut().zip(sides) {
            let (least, most) = match points {
                [one, other, end] if !handles => reach(side(&from), [side(one), side(other), side(end)]),
                _ => points.iter().map(side).fold((f64::INFINITY, f64::NEG_INFINITY), |held, value| (held.0.min(value), held.1.max(value))),
            };
            *held = (held.0.min(least), held.1.max(most));
        }
        from = points[points.len() - 1];
    }
    let [(left, right), (top, bottom)] = reached;
    let (width, height) = (right - left, bottom - top);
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
    Ok((geometry, [left, top, width, height]))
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
        // The points of a drawn shape, one in a row.
        for class in ["Shape", "ShapeRange"] {
            handlers.on(class, "Vertices", InvokeKind::Get, |m, t, c| {
                no_args(c)?;
                let AutoValue::Object(nodes) = m.invoke_named(t, "Nodes", InvokeKind::Get, &[])? else { return Err(busy()) };
                // Of a shape without points of its own, a line fails in another way than the rest (Excel 16.0.20729).
                let points = match m.nodes_of(&nodes) {
                    Ok(points) => points,
                    Err(AutoError::Excel { number: 1004, .. }) => {
                        let line = geometry::integer(&m.invoke_named(t, "Connector", InvokeKind::Get, &[])?)? != 0;
                        return Err(if line { AutoError::excel(-2147467259, "Method 'Vertices' of object 'Shape' failed") } else { geometry::type_mismatch() });
                    }
                    Err(error) => return Err(error),
                };
                if points.is_empty() {
                    return Err(AutoError::excel(-2147024891, "Access is denied."));
                }
                let mut values = Vec::with_capacity(points.len() * 2);
                for (at, ..) in &points {
                    let (x, y) = m.on_page(&nodes, *at)?;
                    values.extend([AutoValue::R4(x as f32), AutoValue::R4(y as f32)]);
                }
                Ok(AutoValue::Array(Box::new(calc_object_model::AutoArray {
                    shape: calc_object_model::AutoArrayShape::Matrix { rows: points.len() as u32, columns: 2, lower: (1, 1) },
                    values: values.into(),
                })))
            });
        }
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
                let ((mut x, mut y), mut curve, first) = *nodes.get(at as usize - 1).ok_or_else(out_of_range)?;
                // A curve begins at the node before it.
                curve |= nodes.get(at as usize).is_some_and(|next| next.1);
                if c.member.name == "Points" {
                    (x, y) = m.on_page(t, (x, y))?;
                }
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
        handlers.on("ShapeNodes", "SetPosition", Method, |m, t, c| {
            let [index, x, y] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let (index, to) = (geometry::integer(index)?, (number(x)?, number(y)?));
            m.change_nodes(t, c, |path, nodes| {
                let at = node_at("SetPosition", index, nodes)?;
                *path.iter_mut().flat_map(Segment::points_mut).nth(at).ok_or_else(out_of_range)? = to;
                Ok(())
            })
        });
        handlers.on("ShapeNodes", "Delete", Method, |m, t, c| {
            let [index] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let index = geometry::integer(index)?;
            m.change_nodes(t, c, |path, nodes| {
                let at = node_at("Delete", index, nodes)?;
                let (piece, _) = piece_of(path, at).ok_or_else(out_of_range)?;
                // A curve goes with any of its three points.
                path.remove(piece);
                // The path begins at the point that comes first now.
                if let Some(first) = path.first().and_then(|segment| segment.points().last()).copied() {
                    path[0] = Segment::Move(first);
                }
                Ok(())
            })
        });
        // Insert(Index, SegmentType, EditingType, X1, Y1, [X2, Y2, X3, Y3]): a point after another one.
        handlers.on("ShapeNodes", "Insert", Method, |m, t, c| {
            if !(5..=9).contains(&c.args.len()) {
                return Err(geometry::bad_count());
            }
            let place = |at: usize| Ok::<_, AutoError>((number(c.arg(at))?, number(c.arg(at + 1))?));
            let index = geometry::integer(c.arg(0))?;
            let piece = match (geometry::integer(c.arg(1))?, geometry::integer(c.arg(2))?) {
                (0, 0) => Segment::Line(place(3)?),
                (1, 1) if c.args.len() == 9 => Segment::Curve([place(3)?, place(5)?, place(7)?]),
                (0 | 1, 0 | 1) => return Err(AutoError::not_modelled("ShapeNodes.Insert of a curve that Excel bends itself", FREEFORMS)),
                _ => return Err(out_of_range()),
            };
            m.change_nodes(t, c, |path, nodes| {
                let at = node_at("Insert", index, nodes)?;
                let (before, _) = piece_of(path, at).ok_or_else(out_of_range)?;
                path.insert(before + 1, piece);
                Ok(())
            })
        });
        for member in ["BeginDisconnect", "EndDisconnect"] {
            handlers.on("ConnectorFormat", member, Method, |m, t, c| {
                no_args(c)?;
                let id = Self::shape_id_of(t)?;
                m.shape_command(t, c, ShapeChange::Disconnect { id, begin: c.member.name == "BeginDisconnect" })
            });
        }
        // MsoConnectorType: straight, elbow, curve.
        handlers.on("ConnectorFormat", "Type", InvokeKind::Get, |m, t, c| {
            no_args(c)?;
            let id = Self::shape_id_of(t)?;
            m.read_host(t, |session, sheet, _| {
                let shape = Self::shape_of(session, sheet, id)?;
                if shape.kind != calc_doc_model::ShapeKind::Connector {
                    return Err(only_connectors());
                }
                Ok(AutoValue::I4(match shape.geometry.as_deref().unwrap_or_default() {
                    elbow if elbow.starts_with("bent") => 2,
                    curve if curve.starts_with("curved") => 3,
                    _ => 1,
                }))
            })
        });
        handlers.on("ConnectorFormat", "Type", InvokeKind::Put, |m, t, c| {
            let [kind] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let preset = match geometry::integer(kind)? {
                1 => "straightConnector1",
                2 => "bentConnector3",
                3 => "curvedConnector3",
                _ => return Err(out_of_range()),
            };
            let id = Self::shape_id_of(t)?;
            m.shape_command(t, c, ShapeChange::Preset { id, geometry: preset.to_owned() })
        });
        handlers.on("Shape", "AutoShapeType", InvokeKind::Put, |m, t, c| {
            let [kind] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let kind = geometry::integer(kind)?;
            let Some((_, preset, _)) = super::drawing_facts::AUTO_SHAPES.iter().find(|(number, ..)| *number == kind) else {
                return Err(AutoError::excel(-2_147_024_809, "The specified value is out of range."));
            };
            let id = Self::shape_id_of(t)?;
            // A line stays a line.
            if m.read_host(t, |session, sheet, _| Ok(Self::shape_of(session, sheet, id)?.kind == calc_doc_model::ShapeKind::Connector))? {
                return Err(AutoError::excel(-2_147_024_809, "The specified value is out of range."));
            }
            m.shape_command(t, c, ShapeChange::Preset { id, geometry: (*preset).to_owned() })
        });
        handlers.on("Shape", "RerouteConnections", Method, |m, t, c| {
            no_args(c)?;
            let id = Self::shape_only(t)?;
            // Of a shape, all connectors that hold on to it; of a connector, itself.
            let connectors = m.read_host(t, |session, sheet, _| {
                let own = Self::shape_of(session, sheet, id)?;
                if own.kind == calc_doc_model::ShapeKind::Connector {
                    if own.begin.is_none() || own.end.is_none() {
                        return Err(only_connectors());
                    }
                    return Ok(vec![id]);
                }
                let joined = |end: Option<calc_doc_model::ShapeConnection>| end.is_some_and(|end| end.shape == id);
                Ok(session.host().model().definitions().shapes(sheet).iter()
                    .filter(|shape| (joined(shape.begin) || joined(shape.end)) && shape.begin.is_some() && shape.end.is_some())
                    .map(|shape| shape.id).collect())
            })?;
            if connectors.is_empty() {
                return Err(only_connectors());
            }
            for id in connectors {
                m.shape_command(t, c, ShapeChange::Reroute { id })?;
            }
            Ok(AutoValue::Empty)
        });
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

    /// Where a point of a shape lies on the page, the shape turned as it is.
    fn on_page(&self, target: &ObjectRef, at: (f64, f64)) -> Result<(f64, f64), AutoError> {
        let (workbook, sheet, item) = Self::report_key(target)?;
        let ReportItem::ShapeLook(id, _) = item else { return Err(geometry::type_mismatch()) };
        let AutoValue::Object(shape) = report(workbook, sheet, "Shape", ReportItem::Shape(id)) else { return Err(busy()) };
        let side = |name: &str| self.invoke_named(&shape, name, InvokeKind::Get, &[]).and_then(|value| number(&value));
        let (sin, cos) = libm::sincos(side("Rotation")?.to_radians());
        let middle = (side("Left")? + side("Width")? / 2.0, side("Top")? + side("Height")? / 2.0);
        let (x, y) = (at.0 - middle.0, at.1 - middle.1);
        Ok((middle.0 + x * cos - y * sin, middle.1 + x * sin + y * cos))
    }

    /// The points of a drawn shape before it is turned, as `ShapeNodes` counts them: the place of each in points, whether it is of a curve, and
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

    /// Changes the points of a freeform: `change` gets the pieces of its one path.
    fn change_nodes(&self, target: &ObjectRef, call: &Call<'_>, change: impl FnOnce(&mut Vec<Segment>, &[((f64, f64), bool, bool)]) -> Result<(), AutoError>) -> Reply {
        let nodes = self.nodes_of(target)?;
        let ReportItem::ShapeLook(id, _) = Self::report_key(target)?.2 else { return Err(geometry::type_mismatch()) };
        if nodes.iter().filter(|node| node.2).count() != 1 {
            return Err(AutoError::not_modelled("Changing the nodes of a shape with several paths", FREEFORMS));
        }
        let closed = self.read_host(target, |session, sheet, _| {
            Ok(Self::shape_of(session, sheet, id)?.custom_geometry.is_some_and(|own| {
                own.paths.iter().any(|path| path.commands.contains(&GeometryCommand::Close))
            }))
        })?;
        let mut path = Vec::new();
        let mut rest = nodes.as_slice();
        while let [(at, curve, first), after @ ..] = rest {
            if *curve {
                // The last point of a closed curve is the first of all, which the nodes leave out.
                let end = |at: usize| after.get(at).map_or(nodes[0].0, |node| node.0);
                path.push(Segment::Curve([*at, end(0), end(1)]));
                rest = after.get(2..).unwrap_or_default();
            } else {
                path.push(if *first { Segment::Move(*at) } else { Segment::Line(*at) });
                rest = after;
            }
        }
        let start = nodes[0].0;
        if closed && path.last().and_then(|segment| segment.points().last()) != Some(&start) {
            path.push(Segment::Line(start));
        }
        change(&mut path, &nodes)?;
        if path.iter().map(|segment| segment.points().len()).sum::<usize>() < if closed { 3 } else { 2 } {
            // Two points stay, without an error.
            return Ok(AutoValue::Empty);
        }
        // The first point moved takes the closing one along.
        if closed && let Some(start) = path[0].points().first().copied()
            && let Some(last) = path.last_mut() {
            match last {
                Segment::Curve(points) => points[2] = start,
                Segment::Move(at) | Segment::Line(at) | Segment::Smooth(at) => *at = start,
            }
        }
        let (geometry, place) = drawn(&path, false)?;
        self.shape_command(target, call, ShapeChange::Reshape { id, geometry: Box::new(geometry), place: place.map(Points::new) })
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
        let (geometry, [left, top, width, height]) = drawn(path, true)?;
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
