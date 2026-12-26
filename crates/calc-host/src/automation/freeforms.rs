//! Shapes that a macro draws from points (dc-3zb90): `Shapes.AddPolyline`, `AddCurve`, and `BuildFreeform` with
//! `FreeformBuilder.AddNodes` and `ConvertToShape`. Not compared with Excel yet.
use super::report::report;
use super::report_draw::number;
use super::*;
use crate::{Points, ShapeChange, WorkbookCommand};
use InvokeKind::Method;
use calc_doc_model::{CustomGeometry, GeometryCommand, GeometryPath, GeometryPoint};
use calc_object_model::ReportItem;

const FREEFORMS: &str = "dc-3zb90";
const EMU: f64 = 12_700.0;

/// One piece of a freeform, its points on the sheet, in points.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Segment {
    Move((f64, f64)),
    Line((f64, f64)),
    Curve([(f64, f64); 3]),
}

impl Segment {
    fn points(&self) -> &[(f64, f64)] {
        match self {
            Segment::Move(at) | Segment::Line(at) => std::slice::from_ref(at),
            Segment::Curve(points) => points,
        }
    }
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
            m.add_freeform(t, c, &path)
        });
        handlers.on("Shapes", "AddCurve", Method, |m, t, c| {
            let [given] = c.args.as_slice() else { return Err(geometry::bad_count()) };
            let points = points(given)?;
            // The first point, then three for each curve.
            if points.len() < 4 || points.len() % 3 != 1 {
                return Err(out_of_range());
            }
            let mut path = vec![Segment::Move(points[0])];
            path.extend(points[1..].chunks_exact(3).map(|three| Segment::Curve([three[0], three[1], three[2]])));
            m.add_freeform(t, c, &path)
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
                // Excel draws a smooth curve through the point, by a rule of its own.
                (true, false) => return Err(AutoError::not_modelled("FreeformBuilder.AddNodes with a curve that Excel bends itself", FREEFORMS)),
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

    fn freeform_of(target: &ObjectRef) -> Result<(usize, ReportItem), AutoError> {
        match Self::report_key(target)?.2 {
            ReportItem::Freeform(at, drawing) => Ok((at as usize, *drawing)),
            _ => Err(geometry::type_mismatch()),
        }
    }

    /// Puts the path on the drawing `target`: its rectangle is the one its points fill, and it is closed when it ends
    /// where it began.
    fn add_freeform(&self, target: &ObjectRef, call: &Call<'_>, path: &[Segment]) -> Reply {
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
            Segment::Line(at) => GeometryCommand::Line(point(*at)),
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
                    name: format!("Freeform: Shape {}", next - 1),
                }),
            })
        })?;
        Ok(report(workbook, sheet, "Shape", ReportItem::Shape(id.ok_or_else(busy)?)))
    }
}
