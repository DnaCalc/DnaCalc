//! The object behind a shape (dc-3zb90): `Shape.OLEFormat` with its `Object`, and `Shape.DrawingObject`. A macro reaches a
//! Forms control's `Value` or `Caption` through them. Not compared with Excel yet.
use super::report::report;
use super::*;
use InvokeKind::{Get, Method};
use calc_object_model::ReportItem;

impl WorkbookAutomation {
    pub(super) fn register_drawing_objects(handlers: &mut Handlers<Self>) {
        handlers.on("Shape", "OLEFormat", Get, |m, t, c| {
            no_args(c)?;
            let (workbook, sheet, item) = Self::report_key(t)?;
            let AutoValue::Object(object) = m.object_behind(t)? else { return Err(geometry::type_mismatch()) };
            // A drawn shape, a picture or a chart holds no object of its own.
            if !matches!(&object.key, ObjectKey::Report { item: ReportItem::FormControl(..) | ReportItem::OleObject(_), .. }) {
                return Err(AutoError::excel(-2147024809, "The specified value is out of range."));
            }
            Ok(report(workbook, sheet, "OLEFormat", item))
        });
        handlers.on("Shape", "DrawingObject", Get, |m, t, c| {
            no_args(c)?;
            m.object_behind(t)
        });
        handlers.on("OLEFormat", "Object", Get, |m, t, c| {
            no_args(c)?;
            m.object_behind(t)
        });
        handlers.on("OLEFormat", "Activate", Method, |m, t, c| {
            no_args(c)?;
            let AutoValue::Object(object) = m.object_behind(t)? else { return Err(geometry::type_mismatch()) };
            m.invoke_named(&object, "Select", Method, &[])
        });
    }

    /// The object of the older classes that a shape is: a `CheckBox`, a `TextBox`, a `ChartObject`, an `OLEObject`.
    fn object_behind(&self, target: &ObjectRef) -> Reply {
        let (workbook, sheet, item) = Self::report_key(target)?;
        let (class, item) = self.read_host(target, |session, sheet, _| {
            if let ReportItem::Shape(id) = &item {
                let shapes = session.host().shapes(sheet);
                let kept = shapes.iter().find(|shape| shape.id == *id).filter(|shape| shape.kept.is_some());
                if let Some(shape) = kept.filter(|shape| matches!(shape.kept.as_deref(), Some("ActiveX control" | "OLE object"))) {
                    return Ok(("OLEObject", ReportItem::OleObject(shape.name.clone())));
                }
            }
            let object = match &item {
                ReportItem::ChartShape(part) => ReportItem::ChartObject(part.clone()),
                other => other.clone(),
            };
            Ok((Self::drawing_class(session, sheet, &item)?, object))
        })?;
        Ok(report(workbook, sheet, class, item))
    }
}
